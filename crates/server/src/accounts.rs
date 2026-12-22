//! Local password administration, versioned storage and worker-side game admission.
//!
//! Startup and CLI work run synchronously. Online checks have a single database owner.
use crate::settings::Auth;
use anyhow::{Context, ensure};
use argon2::{
    Argon2, Params, PasswordHash, PasswordHasher, PasswordVerifier,
    password_hash::{
        SaltString,
        rand_core::{OsRng, RngCore},
    },
};
use protocol::login::AccessDenied;
use protocol::social::{self, Ticket, TicketId};
use rusqlite::{Connection, OptionalExtension, params};
use std::net::Ipv4Addr;
use std::{
    io::{self, IsTerminal, Read},
    path::Path,
    time::Duration,
};

/// Opens `path` and atomically initializes the account schema if needed.
///
/// # Errors
///
/// Propagates directory, SQLite and migration errors, including newer schemas.
pub(crate) fn open(path: &Path) -> anyhow::Result<Connection> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut db = Connection::open(path)?;
    db.busy_timeout(Duration::from_secs(3))?;
    db.pragma_update(None, "foreign_keys", true)?;
    let tx = db.transaction()?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
    match version {
        0 => tx.execute_batch(
            "CREATE TABLE players (
            id INTEGER PRIMARY KEY,
            username TEXT NOT NULL UNIQUE CHECK(length(username) BETWEEN 1 AND 64),
            password_phc TEXT NOT NULL CHECK(length(password_phc) BETWEEN 1 AND 256),
            created_at INTEGER NOT NULL DEFAULT (unixepoch())
        ) STRICT;
        PRAGMA user_version=1;",
        )?,
        1..=3 => {
            tx.prepare("SELECT id, username, password_phc, created_at FROM players LIMIT 0")?;
        }
        _ => anyhow::bail!("unsupported database schema version {version}"),
    }
    if version < 2 {
        migrate(&tx)?;
    }
    if version < 3 {
        add_ip_history(&tx)?;
    }
    tx.prepare(
        "SELECT username_key,game_credential,registered_ip,last_login FROM players LIMIT 0",
    )?;
    tx.prepare("SELECT username_key, reason FROM bans LIMIT 0")?;
    tx.prepare(
        "SELECT player_id, ip, first_seen, last_seen, connections FROM player_ip_history LIMIT 0",
    )?;
    tx.prepare(
        "SELECT player_id, username, ip, first_seen, last_seen, connections
         FROM player_ip_summary LIMIT 0",
    )?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS support_tickets (
            id INTEGER PRIMARY KEY CHECK(id BETWEEN 1 AND 2147483647),
            player_id INTEGER NOT NULL REFERENCES players(id),
            message TEXT NOT NULL CHECK(length(CAST(message AS BLOB)) BETWEEN 1 AND 2048),
            created_at INTEGER NOT NULL DEFAULT (unixepoch()),
            viewed INTEGER NOT NULL DEFAULT 0 CHECK(viewed IN (0, 1)),
            UNIQUE(player_id, message)
         ) STRICT;
         CREATE INDEX IF NOT EXISTS tickets_by_owner ON support_tickets(player_id, id);",
    )?;
    tx.prepare("SELECT id, player_id, message, created_at, viewed FROM support_tickets LIMIT 0")?;
    tx.commit()?;
    Ok(db)
}

/// Stable SQLite account identifier used by both admission and simulation.
pub(crate) use world::simulation::PlayerId;

/// Ten worst-case rows fit in 45 reliable fragments at the minimum MTU.
const TICKET_LIMIT: u8 = 10;

/// Returns the private ticket list for `player` after saving `messages` on `db`.
///
/// The worker supplies an empty slice for a read. Identical messages from
/// one account share a row. At capacity, new messages leave the list intact.
/// Only the authenticated account ID selects rows and the displayed name.
///
/// # Errors
///
/// Rejects missing accounts, malformed records or messages and storage
/// failures. The transaction commits only after encoding the full response.
pub(crate) fn ticket_list(
    db: &mut Connection,
    player: PlayerId,
    messages: &[String],
) -> anyhow::Result<Vec<u8>> {
    let tx = db.transaction()?;
    let author: String = tx.query_row(
        "SELECT CASE WHEN length(CAST(username AS BLOB)) BETWEEN 1 AND 256 THEN username END
         FROM players WHERE id=?1",
        [player.0],
        |row| row.get(0),
    )?;
    if !messages.is_empty() {
        let mut insert = tx.prepare_cached(
            "INSERT INTO support_tickets(player_id, message)
             SELECT ?1, ?2 WHERE (SELECT count(*) FROM support_tickets WHERE player_id=?1) < ?3
             ON CONFLICT(player_id, message) DO NOTHING",
        )?;
        for message in messages {
            ensure!(
                message.len() <= 2048
                    && !message.trim().is_empty()
                    && !message.chars().any(char::is_control),
                "invalid ticket text"
            );
            insert.execute(params![player.0, message, TICKET_LIMIT])?;
        }
    }
    let rows = tx
        .prepare_cached(
            "SELECT id, CASE WHEN length(CAST(message AS BLOB)) BETWEEN 1 AND 2048
                             THEN message END, viewed
             FROM support_tickets WHERE player_id=?1 ORDER BY id LIMIT ?2",
        )?
        .query_map(params![player.0, TICKET_LIMIT + 1], |row| {
            Ok((
                row.get::<_, i32>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, u8>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ensure!(
        rows.len() <= usize::from(TICKET_LIMIT),
        "too many stored tickets"
    );
    let mut tickets = Vec::with_capacity(rows.len());
    for (id, text, viewed) in &rows {
        ensure!(*viewed <= 1, "invalid ticket viewing state");
        tickets.push(Ticket {
            id: TicketId(*id),
            author: &author,
            text,
            viewed: *viewed == 1,
        });
    }
    let reply = social::tickets(&tickets)?;
    tx.commit()?;
    Ok(reply)
}

/// Successful admission to the world setup boundary.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Grant {
    /// Database identity of this session.
    pub(crate) player: PlayerId,
    /// Whether this admission created the account.
    pub(crate) registered: bool,
}

/// Adds canonical account keys and preserves legacy password verifiers.
///
/// # Errors
///
/// Aborts the enclosing `tx` on schema errors, invalid names or case collisions.
fn migrate(tx: &rusqlite::Transaction<'_>) -> anyhow::Result<()> {
    tx.execute_batch("ALTER TABLE players ADD COLUMN username_key TEXT;
    ALTER TABLE players ADD COLUMN game_credential INTEGER NOT NULL DEFAULT 0 CHECK(game_credential IN (0,1));
    ALTER TABLE players ADD COLUMN registered_ip INTEGER;
    ALTER TABLE players ADD COLUMN last_login INTEGER;
    CREATE UNIQUE INDEX players_key ON players(username_key);
    CREATE INDEX players_registration ON players(registered_ip);
    CREATE TABLE bans(username_key TEXT PRIMARY KEY,reason TEXT NOT NULL CHECK(length(reason)<=256)) STRICT;")?;
    let mut names = tx.prepare(
        "SELECT id, CASE WHEN length(CAST(username AS BLOB)) <= 256 THEN username END FROM players",
    )?;
    let mut rows = names.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let name: String = row.get(1)?;
        tx.execute(
            "UPDATE players SET username_key=? WHERE id=?",
            params![name.to_lowercase(), id],
        )
        .context("migrate unique account names")?;
    }
    tx.pragma_update(None, "user_version", 2)?;
    Ok(())
}

/// Adds one connection counter per account and IPv4 address to version 2 storage.
///
/// The caller commits `tx` after validating the complete schema. Registration
/// and Login alone do not prove world entry, so the history starts empty.
///
/// # Errors
///
/// Returns SQLite schema or version errors. Roll back `tx` on failure.
fn add_ip_history(tx: &rusqlite::Transaction<'_>) -> anyhow::Result<()> {
    tx.execute_batch(
        "CREATE TABLE player_ip_history (
            player_id INTEGER NOT NULL REFERENCES players(id),
            ip INTEGER NOT NULL CHECK(ip BETWEEN 0 AND 4294967295),
            first_seen INTEGER NOT NULL DEFAULT (unixepoch()),
            last_seen INTEGER NOT NULL DEFAULT (unixepoch()) CHECK(last_seen>=first_seen),
            connections INTEGER NOT NULL DEFAULT 1 CHECK(connections>0),
            PRIMARY KEY(player_id, ip)
        ) STRICT, WITHOUT ROWID;
        CREATE INDEX player_ip_by_address ON player_ip_history(ip, player_id);
        CREATE VIEW player_ip_summary AS
        SELECT h.player_id, p.username,
               printf('%d.%d.%d.%d', h.ip >> 24, (h.ip >> 16) & 255,
                      (h.ip >> 8) & 255, h.ip & 255) AS ip,
               h.first_seen, h.last_seen, h.connections
        FROM player_ip_history h JOIN players p ON p.id=h.player_id;",
    )?;
    tx.pragma_update(None, "user_version", 3)?;
    Ok(())
}

/// Counts an acknowledged world admission for `player` from the transport's `ip`.
///
/// Call once on the worker owning `db` after the client acknowledges the
/// reliable `ConnectedPlayer` response. IPv4 uses the same unsigned integer
/// representation as registration. A single atomic upsert preserves the
/// first observation, advances the last timestamp in Unix seconds without
/// moving backwards and counts reconnects within the same second.
///
/// # Errors
///
/// Propagates storage failures and rejects references to unknown accounts.
pub(crate) fn record_connection(
    db: &Connection,
    player: PlayerId,
    ip: Ipv4Addr,
) -> anyhow::Result<()> {
    let rows = db
        .prepare_cached(
            "INSERT INTO player_ip_history(player_id, ip) VALUES(?1, ?2)
             ON CONFLICT(player_id, ip) DO UPDATE SET
               last_seen=max(player_ip_history.last_seen, excluded.last_seen),
               connections=player_ip_history.connections+1",
        )?
        .execute(params![player.0, u32::from(ip)])?;
    ensure!(rows == 1, "connection history was not recorded");
    Ok(())
}

/// Returns a bounded Argon2id engine for both local and online checks.
///
/// # Errors
///
/// Reports inconsistent local memory, time, lane or output settings.
fn engine() -> anyhow::Result<Argon2<'static>> {
    Ok(Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        Params::new(19 * 1024, 2, 1, Some(32))?,
    ))
}

/// Hashes `secret` with a fresh 128-bit salt and returns its PHC string.
///
/// # Errors
///
/// Propagates randomness, salt encoding and hash computation failures.
fn hash(secret: &[u8]) -> anyhow::Result<String> {
    let mut salt = [0u8; 16];
    OsRng
        .try_fill_bytes(&mut salt)
        .map_err(|_| anyhow::anyhow!("salt generation failed"))?;
    let salt = SaltString::encode_b64(&salt)?;
    Ok(engine()?.hash_password(secret, &salt)?.to_string())
}

/// Compares `secret` with `phc` and returns false only for an ordinary mismatch.
///
/// # Errors
///
/// Rejects malformed or unexpected parameters before allocating Argon2 memory.
fn matches_hash(secret: &[u8], phc: &str) -> anyhow::Result<bool> {
    let hash = PasswordHash::new(phc)?;
    let engine = engine()?;
    ensure!(
        hash.algorithm.as_str() == "argon2id"
            && hash.version == Some(19)
            && Params::try_from(&hash)? == *engine.params(),
        "unsupported account password format"
    );
    match engine.verify_password(secret, &hash) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::Password) => Ok(false),
        Err(error) => Err(error.into()),
    }
}

/// Converts a local `password` to the credential carried by this game build.
///
/// # Errors
///
/// Rejects empty passwords and failures in the client-compatible transform.
fn credential(password: &str) -> anyhow::Result<Vec<u8>> {
    use md5::{Digest, Md5};
    use std::fmt::Write;

    ensure!(!password.is_empty(), "password required");
    let mut digest = String::with_capacity(32);
    for byte in Md5::digest(password.as_bytes()) {
        write!(&mut digest, "{byte:02x}")?;
    }
    crate::settings::transport_secret(&digest)
}

/// Checks the trimmed `name` against the reference rules and `allow_non_ascii`.
///
/// # Errors
///
/// Returns a localized rejection for invalid characters, length or reserved names.
pub(crate) fn validate_name(name: &str, allow_non_ascii: bool) -> Result<(), AccessDenied> {
    if !allow_non_ascii && !name.is_ascii() {
        return Err(AccessDenied::NonAsciiCharacters);
    }
    if !(2..=32).contains(&name.encode_utf16().count())
        || name.trim() != name
        || name
            .chars()
            .any(|c| c.is_control() || ";@$,\\/.'?\"".contains(c))
        || (name != "admin" && name.to_lowercase().starts_with("admin"))
    {
        return Err(AccessDenied::InvalidUsername);
    }
    Ok(())
}

/// Changes the local account ban for `name` in `db`, including unregistered names.
///
/// `reason` is absent when unbanning, empty for an unexplained ban or public
/// text for the client. A ban applies to all case variants on future logins.
///
/// # Errors
///
/// Rejects invalid names or reasons, missing bans on removal and database errors.
pub(crate) fn ban(db: &Connection, name: &str, reason: Option<&str>) -> anyhow::Result<()> {
    validate_name(name, true).map_err(|_| anyhow::anyhow!("invalid account name"))?;
    let key = name.to_lowercase();
    if let Some(reason) = reason {
        if !reason.is_empty() {
            AccessDenied::BannedReason(reason.to_owned()).encode()?;
        }
        db.execute(
            "INSERT INTO bans (username_key,reason) VALUES (?1,?2)
            ON CONFLICT(username_key) DO UPDATE SET reason=excluded.reason",
            params![key, reason],
        )?;
    } else {
        ensure!(
            db.execute("DELETE FROM bans WHERE username_key=?", [key])? == 1,
            "no matching ban"
        );
    }
    Ok(())
}

/// Stored verifier and canonical spelling for a single lookup.
struct Account {
    /// Internal immutable identifier.
    id: PlayerId,
    /// Case-sensitive account name.
    name: String,
    /// Bounded local PHC string.
    phc: String,
    /// False for a legacy CLI password awaiting local migration.
    game: bool,
}

/// Finds `name` case-insensitively in `db`, preserving exact spelling.
///
/// # Errors
///
/// Propagates database failures and rejects malformed rows without treating them as missing.
fn lookup(db: &Connection, name: &str) -> anyhow::Result<Option<Account>> {
    Ok(db
        .query_row(
            "SELECT id,
        CASE WHEN length(CAST(username AS BLOB))<=256 THEN username END,
        CASE WHEN length(CAST(password_phc AS BLOB))<=256 THEN password_phc END,
        game_credential FROM players WHERE username_key=?",
            [name.to_lowercase()],
            |row| {
                Ok(Account {
                    id: PlayerId(row.get(0)?),
                    name: row.get(1)?,
                    phc: row.get(2)?,
                    game: row.get(3)?,
                })
            },
        )
        .optional()?)
}

/// Checks `name` and game `secret` under `policy` for source `ip`.
///
/// Runs only on the dedicated database worker. A successful transaction updates
/// the last login or creates exactly one account. `cancelled` prevents committing
/// work for a session that expired during password processing.
///
/// # Errors
///
/// An outer failure denotes storage or password engine errors. An inner error
/// is a client denial. Both roll back the transaction.
pub(crate) fn authenticate(
    db: &mut Connection,
    policy: Auth,
    ip: Ipv4Addr,
    name: &str,
    secret: &[u8],
    cancelled: impl Fn() -> bool,
) -> anyhow::Result<Result<Grant, AccessDenied>> {
    let key = name.to_lowercase();
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let ban: Option<String> = tx
        .query_row(
            "SELECT CASE WHEN length(CAST(reason AS BLOB))<=256 THEN reason END
         FROM bans WHERE username_key=?",
            [&key],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(reason) = ban {
        return Ok(Err(if reason.is_empty() {
            AccessDenied::Banned
        } else {
            AccessDenied::BannedReason(reason)
        }));
    }
    let grant = if let Some(account) = lookup(&tx, name)? {
        if !account.game || !matches_hash(secret, &account.phc)? {
            return Ok(Err(AccessDenied::InvalidUsernamePassword));
        }
        if name != account.name {
            return Ok(Err(AccessDenied::InvalidUsername));
        }
        tx.execute(
            "UPDATE players SET last_login=unixepoch() WHERE id=?",
            [account.id.0],
        )?;
        Grant {
            player: account.id,
            registered: false,
        }
    } else {
        if !policy.auto_register || name == "admin" {
            return Ok(Err(AccessDenied::UnknownUsername));
        }
        let ip = u32::from(ip);
        if policy.max_accounts_per_ip != 0 {
            let count: i64 = tx.query_row(
                "SELECT count(*) FROM players WHERE registered_ip=?",
                [ip],
                |r| r.get(0),
            )?;
            if count >= i64::from(policy.max_accounts_per_ip) {
                return Ok(Err(AccessDenied::MaxAccountsReached));
            }
        }
        let phc = hash(secret)?;
        tx.execute("INSERT INTO players (username,username_key,password_phc,game_credential,registered_ip,last_login)
            VALUES (?1,?2,?3,1,?4,unixepoch())",params![name,key,phc,ip])?;
        Grant {
            player: PlayerId(tx.last_insert_rowid()),
            registered: true,
        }
    };
    if cancelled() {
        return Ok(Err(AccessDenied::Denied));
    }
    tx.commit()?;
    Ok(Ok(grant))
}

/// Reads one piped password for `action` and local account `name` in `db`.
///
/// # Errors
///
/// Requires a noninteractive UTF-8 input of at most 1,024 bytes plus a line ending.
/// Propagates validation, password processing and database failures.
pub(crate) fn run(db: &Connection, action: &str, name: &str) -> anyhow::Result<()> {
    ensure!(
        !io::stdin().is_terminal(),
        "pipe the password through standard input"
    );
    let mut input = String::new();
    io::stdin().lock().take(1027).read_to_string(&mut input)?;
    let password = input
        .strip_suffix("\r\n")
        .or_else(|| input.strip_suffix('\n'))
        .unwrap_or(&input);
    apply(db, action, name, password)
}

/// Creates, checks or upgrades `name` with `password` in `db` as requested by `action`.
///
/// # Errors
///
/// Rejects invalid values, unknown actions, duplicate accounts, failed authentication,
/// unexpected stored hash parameters and I/O or entropy failures.
fn apply(db: &Connection, action: &str, name: &str, password: &str) -> anyhow::Result<()> {
    ensure!(
        (1..=64).contains(&name.encode_utf16().count())
            && name.trim() == name
            && !name.chars().any(char::is_control),
        "invalid account name"
    );
    ensure!(
        (1..=1024).contains(&password.len()) && !password.contains(['\n', '\r', '\0']),
        "invalid password input"
    );
    match action {
        "create" => {
            validate_name(name, true).map_err(|_| anyhow::anyhow!("invalid game account name"))?;
            let phc = hash(&credential(password)?)?;
            db.execute(
                "INSERT INTO players (username,username_key,password_phc,game_credential)
                VALUES (?1,?2,?3,1)",
                params![name, name.to_lowercase(), phc],
            )
            .context("create local account")?;
        }
        "verify" => {
            let account = lookup(db, name)?.context("account verification failed")?;
            ensure!(name == account.name, "account verification failed");
            if account.game {
                ensure!(
                    matches_hash(&credential(password)?, &account.phc)?,
                    "account verification failed"
                );
            } else {
                ensure!(
                    matches_hash(password.as_bytes(), &account.phc)?,
                    "account verification failed"
                );
                let phc = hash(&credential(password)?)?;
                let changed = db.execute(
                    "UPDATE players SET password_phc=?1,game_credential=1
                     WHERE id=?2 AND password_phc=?3 AND game_credential=0",
                    params![phc, account.id.0, account.phc],
                )?;
                ensure!(changed == 1, "account changed during upgrade");
            }
        }
        _ => anyhow::bail!("unknown account operation"),
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/accounts.rs"]
mod tests;
