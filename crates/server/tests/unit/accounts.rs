//! Private local account lifecycle tests.
use super::*;

/// Upgrades a version 2 file without treating a registration IP as a played session.
///
/// # Errors
///
/// Propagates creation, migration, query and cleanup failures for the isolated file.
///
/// # Panics
///
/// Fails on lost users or bans, a wrong schema version or invented IP events.
#[test]
fn migrate_connection_history() -> anyhow::Result<()> {
    let dir = std::env::temp_dir().join(format!("ruzoid-ip-history-{}", std::process::id()));
    std::fs::create_dir(&dir)?;
    let path = dir.join("players.sqlite3");
    let db = Connection::open(&path)?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT, password_phc TEXT,
                              created_at INTEGER, username_key TEXT, game_credential INTEGER,
                              registered_ip INTEGER, last_login INTEGER);
         INSERT INTO players VALUES(7,'Legacy','legacy-verifier',100,'legacy',1,3221225985,200);
         CREATE TABLE bans(username_key TEXT PRIMARY KEY, reason TEXT NOT NULL);
         INSERT INTO bans VALUES('blocked','test');
         PRAGMA user_version=2;",
    )?;
    drop(db);
    let db = open(&path)?;
    let version: i64 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let preserved: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM players WHERE id=7 AND registered_ip=3221225985
          AND password_phc='legacy-verifier' AND last_login=200 AND username_key='legacy')
         AND EXISTS(SELECT 1 FROM bans WHERE username_key='blocked')",
        [],
        |row| row.get(0),
    )?;
    let empty = db.query_row("SELECT count(*) FROM player_ip_history", [], |row| {
        row.get::<_, i64>(0)
    });
    drop(db);
    std::fs::remove_file(path)?;
    std::fs::remove_dir(dir)?;
    assert_eq!(version, 3);
    assert!(preserved);
    assert_eq!(empty?, 0);
    Ok(())
}

/// A thousand admissions from one address update exactly one row.
///
/// # Errors
///
/// Propagates storage and counter lookup failures.
///
/// # Panics
///
/// Fails if the first timestamp changes, the last timestamp moves backwards
/// during clock rollback, or the count loses an admission.
#[test]
fn repeated_connections_update_one_row() -> anyhow::Result<()> {
    let db = open(Path::new(":memory:"))?;
    let ip = Ipv4Addr::new(192, 0, 2, 8);
    db.execute_batch(
        "INSERT INTO players(id, username, username_key, password_phc)
         VALUES(1,'First','first','one');",
    )?;
    record_connection(&db, PlayerId(1), ip)?;
    let first: bool = db.query_row(
        "SELECT first_seen>0 AND first_seen=last_seen AND connections=1
         FROM player_ip_history WHERE player_id=1 AND ip=?1",
        [u32::from(ip)],
        |row| row.get(0),
    )?;
    assert!(first);
    db.execute_batch("UPDATE player_ip_history SET first_seen=100, last_seen=200")?;
    for _ in 1..999 {
        record_connection(&db, PlayerId(1), ip)?;
    }
    let advanced: i64 = db.query_row(
        "SELECT count(*) FROM player_ip_history
         WHERE first_seen=100 AND last_seen>200 AND connections=999",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(advanced, 1);
    // A previous observation ahead of the system clock must not be lost.
    db.execute("UPDATE player_ip_history SET last_seen=?1", [i64::MAX])?;
    record_connection(&db, PlayerId(1), ip)?;
    let summary: (i64, i64, i64, i64) = db.query_row(
        "SELECT count(*), min(first_seen), max(last_seen), sum(connections)
         FROM player_ip_history",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    assert_eq!(summary, (1, 100, i64::MAX, 1000));
    Ok(())
}

/// Separate players can share an IP and one player can use multiple addresses.
///
/// # Errors
///
/// Propagates initialization, insertion and query failures.
///
/// # Panics
///
/// Fails if unknown players are accepted, reconnects disappear, an IPv4
/// address is reversed or grouping merges distinct players or addresses.
#[test]
fn connection_history_by_player_and_ip() -> anyhow::Result<()> {
    let db = open(Path::new(":memory:"))?;
    db.execute_batch(
        "INSERT INTO players(id, username, username_key, password_phc)
         VALUES(1,'First','first','one'),(2,'Second','second','two');",
    )?;
    let shared = Ipv4Addr::new(203, 0, 113, 9);
    let other = Ipv4Addr::new(192, 0, 2, 8);
    assert!(record_connection(&db, PlayerId(3), shared).is_err());
    record_connection(&db, PlayerId(1), shared)?;
    record_connection(&db, PlayerId(2), shared)?;
    record_connection(&db, PlayerId(1), other)?;
    record_connection(&db, PlayerId(1), shared)?;
    let stored: i64 = db.query_row(
        "SELECT count(*) FROM player_ip_history WHERE ip=?1 AND first_seen>0",
        [u32::from(shared)],
        |row| row.get(0),
    )?;
    assert_eq!(stored, 2);
    db.execute_batch("UPDATE players SET username='Renamed', username_key='renamed' WHERE id=1;")?;
    let mut statement = db.prepare(
        "SELECT username, ip, connections
         FROM player_ip_summary ORDER BY player_id, ip",
    )?;
    let groups = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(
        groups,
        [
            ("Renamed".to_owned(), other.to_string(), 1),
            ("Renamed".to_owned(), shared.to_string(), 2),
            ("Second".to_owned(), shared.to_string(), 1),
        ]
    );
    Ok(())
}

/// Verifies independent salts, persisted hashes and rejection of invalid input.
///
/// # Panics
///
/// Fails on any authentication, schema or storage invariant violation.
#[test]
fn account_lifecycle() {
    let db = open(Path::new(":memory:")).unwrap();
    apply(&db, "create", "alice", "synthetic").unwrap();
    apply(&db, "create", "bob", "synthetic").unwrap();
    let count:u32=db.query_row("SELECT COUNT(DISTINCT password_phc) FROM players WHERE password_phc LIKE '$argon2id$%' ",[],|row|row.get(0)).unwrap();
    assert_eq!(count, 2);
    apply(&db, "verify", "alice", "synthetic").unwrap();
    assert!(apply(&db, "verify", "alice", "wrong").is_err());
    assert!(apply(&db, "create", "alice", "another").is_err());
    assert!(apply(&db, "verify", "unknown", "wrong").is_err());
    assert!(apply(&db, "create", "alice", "").is_err());
}

/// Fixed result of calling the installed game with a synthetic local password.
const WIRE: &[u8] = b"$2a$12$O/BFHoDFPrfFaNPAACmWpuPk8jXxHevttuG7mgr.MsPkJd1TvqylG";

/// Registration stores a salted verifier and keeps the original identity on reconnect.
///
/// # Errors
///
/// Propagates storage and transformation failures.
///
/// # Panics
///
/// Fails on incorrect credential conversion, name validation, bans or IP limits.
#[test]
fn game_account() -> anyhow::Result<()> {
    let mut db = open(Path::new(":memory:"))?;
    let policy = Auth {
        max_accounts_per_ip: 1,
        ..Auth::default()
    };
    let ip = Ipv4Addr::LOCALHOST;
    assert_eq!(credential("ruzoid-test")?, WIRE);
    let first = authenticate(&mut db, policy, ip, "NewUser", WIRE, || false)?.unwrap();
    assert!(first.registered);
    let stored = lookup(&db, "newuser")?.unwrap();
    assert!(stored.game && stored.phc.starts_with("$argon2id$") && !stored.phc.contains("2a$12$"));
    assert_eq!(
        authenticate(&mut db, policy, ip, "Second", WIRE, || false)?,
        Err(AccessDenied::MaxAccountsReached)
    );
    assert_eq!(
        authenticate(&mut db, policy, ip, "newuser", WIRE, || false)?,
        Err(AccessDenied::InvalidUsername)
    );
    assert_eq!(
        authenticate(&mut db, policy, ip, "NewUser", b"incorrect", || false)?,
        Err(AccessDenied::InvalidUsernamePassword)
    );
    ban(&db, "NEWUSER", Some("testing"))?;
    assert_eq!(
        authenticate(&mut db, policy, ip, "NewUser", WIRE, || false)?,
        Err(AccessDenied::BannedReason("testing".into()))
    );
    ban(&db, "NewUser", None)?;
    let closed = Auth {
        auto_register: false,
        ..policy
    };
    let login = authenticate(&mut db, closed, ip, "NewUser", WIRE, || false)?.unwrap();
    assert!(!login.registered);
    assert_eq!(login.player, first.player);
    assert_eq!(
        authenticate(&mut db, closed, ip, "Other", WIRE, || false)?,
        Err(AccessDenied::UnknownUsername)
    );
    Ok(())
}

/// Registration cannot replace reserved, banned or cancelled identities.
///
/// # Errors
///
/// Propagates temporary database errors.
///
/// # Panics
///
/// Fails if any denied transaction leaves a player row behind.
#[test]
fn registration_guards() -> anyhow::Result<()> {
    let mut db = open(Path::new(":memory:"))?;
    let ip = Ipv4Addr::LOCALHOST;
    let policy = Auth::default();
    ban(&db, "Blocked", Some(""))?;
    assert_eq!(
        authenticate(&mut db, policy, ip, "blocked", WIRE, || false)?,
        Err(AccessDenied::Banned)
    );
    assert_eq!(
        authenticate(&mut db, policy, ip, "admin", WIRE, || false)?,
        Err(AccessDenied::UnknownUsername)
    );
    assert_eq!(
        authenticate(&mut db, policy, ip, "Expired", WIRE, || true)?,
        Err(AccessDenied::Denied)
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM players", [], |row| row
            .get::<_, u32>(0))?,
        0
    );
    for invalid in [
        "",
        "a",
        "tester.",
        "name@host",
        "AdminUser",
        "admin2",
        "ADMIN",
        "white space ",
        "bad\nname",
        "x$y",
    ] {
        assert_eq!(
            validate_name(invalid, true),
            Err(AccessDenied::InvalidUsername)
        );
    }
    assert_eq!(
        validate_name("Игрок", false),
        Err(AccessDenied::NonAsciiCharacters)
    );
    assert!(validate_name("Игрок", true).is_ok());
    Ok(())
}

/// Existing local password hashes require proof of the original password to migrate.
///
/// # Errors
///
/// Propagates migration, credential and database failures.
///
/// # Panics
///
/// Fails if a network login replaces a legacy verifier or changes the player ID.
#[test]
fn legacy_upgrade() -> anyhow::Result<()> {
    let mut db = Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE players(id INTEGER PRIMARY KEY,username TEXT UNIQUE,password_phc TEXT,created_at INTEGER); PRAGMA user_version=1;")?;
    db.execute(
        "INSERT INTO players VALUES(7,'Legacy',?1,0)",
        [hash(b"ruzoid-test")?],
    )?;
    let tx = db.transaction()?;
    migrate(&tx)?;
    tx.commit()?;
    assert_eq!(
        authenticate(
            &mut db,
            Auth::default(),
            Ipv4Addr::LOCALHOST,
            "Legacy",
            WIRE,
            || false
        )?,
        Err(AccessDenied::InvalidUsernamePassword)
    );
    assert!(apply(&db, "verify", "Legacy", "wrong").is_err());
    assert!(!lookup(&db, "Legacy")?.unwrap().game);
    apply(&db, "verify", "Legacy", "ruzoid-test")?;
    let grant = authenticate(
        &mut db,
        Auth::default(),
        Ipv4Addr::LOCALHOST,
        "Legacy",
        WIRE,
        || false,
    )?
    .unwrap();
    assert_eq!(grant.player, PlayerId(7));
    assert!(!grant.registered);
    Ok(())
}
