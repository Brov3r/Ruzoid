//! Private world map visibility settings, keyed by stable account IDs.

use super::{Connection, PlayerId, ensure, params};

/// Two full restoration messages per viewer and reset.
pub(crate) const LIMIT: usize = 254;

/// Creates the preference table and verifies its columns on `db`.
///
/// # Errors
///
/// Reports an incompatible schema or SQLite failure before world admission.
pub(super) fn initialize(db: &Connection) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS hidden_authors (
             reset_id INTEGER NOT NULL,
             viewer_id INTEGER NOT NULL REFERENCES players(id),
             author_id INTEGER NOT NULL REFERENCES players(id),
             PRIMARY KEY(reset_id,viewer_id,author_id)
         ) STRICT, WITHOUT ROWID;",
    )?;
    db.prepare("SELECT reset_id,viewer_id,author_id FROM hidden_authors LIMIT 0")?;
    Ok(())
}

/// Reads the hidden accounts and current names on `db` for `viewer` and `reset`.
///
/// # Errors
///
/// Rejects missing accounts, unrepresentable names, excess rows or SQLite errors.
pub(crate) fn load(
    db: &Connection,
    reset: i32,
    viewer: PlayerId,
) -> anyhow::Result<Vec<(PlayerId, String)>> {
    let mut statement = db.prepare(
        "SELECT h.author_id,
                CASE WHEN length(CAST(p.username AS BLOB)) BETWEEN 1 AND 128 THEN p.username END
         FROM hidden_authors h LEFT JOIN players p ON p.id=h.author_id
         WHERE h.reset_id=?1 AND h.viewer_id=?2 ORDER BY h.author_id LIMIT ?3",
    )?;
    let mut rows = statement.query(params![reset, viewer.0, i64::try_from(LIMIT + 1)?])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        ensure!(result.len() < LIMIT, "too many hidden map authors");
        let name: String = row.get(1)?;
        ensure!(
            crate::accounts::validate_name(&name, true).is_ok(),
            "invalid map author account"
        );
        result.push((PlayerId(row.get(0)?), name));
    }
    Ok(result)
}

/// Sets `hidden` for `author` on `viewer`'s list in `reset` using one statement on `db`.
///
/// # Errors
///
/// Rejects a stale transition, a full list or a failed write without partial changes.
pub(crate) fn set(
    db: &Connection,
    reset: i32,
    viewer: PlayerId,
    author: PlayerId,
    hidden: bool,
) -> anyhow::Result<()> {
    let affected = if hidden {
        db.execute(
            "INSERT INTO hidden_authors(reset_id,viewer_id,author_id)
             SELECT ?1,?2,?3 WHERE
             (SELECT COUNT(*) FROM hidden_authors WHERE reset_id=?1 AND viewer_id=?2) < ?4",
            params![reset, viewer.0, author.0, i64::try_from(LIMIT)?],
        )?
    } else {
        db.execute(
            "DELETE FROM hidden_authors WHERE reset_id=?1 AND viewer_id=?2 AND author_id=?3",
            params![reset, viewer.0, author.0],
        )?
    };
    ensure!(affected == 1, "map author preference conflict");
    Ok(())
}
