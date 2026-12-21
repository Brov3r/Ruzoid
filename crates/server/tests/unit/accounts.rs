//! Private local account lifecycle tests.
use super::*;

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
