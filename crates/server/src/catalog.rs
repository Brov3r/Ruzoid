//! Opens the built-in content database before player storage or network I/O.

use anyhow::{Context, ensure};
use rusqlite::{Connection, OpenFlags, params};
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Cursor, Read, Write},
    path::Path,
};

/// Cargo produces one database for both the server and the inspection command.
const CONTENT: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/catalog.zip"));

/// Compares an existing `path` against the embedded `image` with bounded buffers.
///
/// Returns false for a missing or different file. No cache contents are
/// passed to SQLite before this verification.
///
/// # Errors
///
/// Propagates access, read and ZIP integrity errors.
fn matches(path: &Path, image: &mut impl Read) -> io::Result<bool> {
    let mut existing = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let mut source = [0; 16384];
    let mut disk = [0; 16384];
    loop {
        let n = image.read(&mut source)?;
        if n == 0 {
            return Ok(existing.read(&mut disk)? == 0);
        }
        let bytes = disk
            .get_mut(..n)
            .ok_or_else(|| io::Error::other("invalid read size"))?;
        if let Err(error) = existing.read_exact(bytes) {
            if error.kind() == io::ErrorKind::UnexpectedEof {
                return Ok(false);
            }
            return Err(error);
        }
        if source.get(..n) != Some(&*bytes) {
            return Ok(false);
        }
    }
}

/// Opens the read-only catalog under `root` and checks the playable item prefix.
///
/// The path is derived from the embedded image, never from an archive filename.
/// Only the disposable cache can be replaced. A complete image is synchronized
/// and renamed in the same directory before the first SQLite query.
///
/// # Errors
///
/// Propagates archive, filesystem, schema and version failures. Refuses
/// inconsistent persistent IDs, even if the image is structurally valid.
pub(super) fn open(root: &Path) -> anyhow::Result<Connection> {
    let mut archive = zip::ZipArchive::new(Cursor::new(CONTENT))?;
    let checksum = archive.by_index(0)?.crc32();
    let dir = root.join("data");
    let path = dir.join(format!(
        "catalog-{}-{checksum:08x}.sqlite3",
        protocol::login::VERSION
    ));
    fs::create_dir_all(&dir)?;
    if !matches(&path, &mut archive.by_index(0)?)? {
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = File::create_new(&temp).context("create catalog cache")?;
        let mut image = archive.by_index(0)?;
        let bytes = io::copy(&mut image, &mut file)?;
        ensure!(bytes == image.size(), "incomplete embedded catalog");
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &path).context("install catalog cache")?;
    }
    let db = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    let build: String = db.query_row("SELECT name FROM catalog WHERE kind='build'", [], |r| {
        r.get(0)
    })?;
    ensure!(build == protocol::login::VERSION, "catalog build mismatch");
    let (keys, _) = crate::wardrobe::world_dictionary()?;
    let mut lookup = db.prepare("SELECT name FROM catalog WHERE kind='item' AND id=?")?;
    for (index, key) in keys.iter().enumerate() {
        let name: String = lookup.query_row([i16::try_from(index)?], |r| r.get(0))?;
        ensure!(
            name.strip_prefix("Base.") == Some(key),
            "item registry mismatch at {index}"
        );
    }
    drop(lookup);
    Ok(db)
}

/// Prints counts or the exact rows selected by `args` from `db`.
///
/// A single group lists its keys. An optional selector is a case-sensitive
/// name or a local numeric ID prefixed by `#`. The skill view filters perks.
///
/// # Errors
///
/// Rejects invalid command arguments, missing matches, database and output errors.
pub(super) fn inspect(db: &Connection, args: &[OsString]) -> anyhow::Result<()> {
    let mut out = io::BufWriter::new(io::stdout().lock());
    if args.is_empty() {
        writeln!(out, "Ruzoid catalog | Build {}", protocol::login::VERSION)?;
        let mut statement = db.prepare("SELECT kind,total FROM counts ORDER BY kind")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            writeln!(
                out,
                "{}\t{}",
                row.get::<_, String>(0)?,
                row.get::<_, u32>(1)?
            )?;
        }
    } else {
        ensure!(
            args.len() <= 2,
            "usage: Ruzoid --catalog [KIND [NAME | #ID]]"
        );
        let kind = args
            .first()
            .and_then(|v| v.to_str())
            .context("invalid catalog kind")?;
        let selector = args
            .get(1)
            .map(|v| v.to_str().context("invalid catalog name"))
            .transpose()?;
        let id = selector
            .and_then(|s| s.strip_prefix('#'))
            .map(str::parse::<u32>)
            .transpose()?;
        let filter = match (selector, id) {
            (_, Some(_)) => "id=?2",
            (Some(_), _) => "name=?2",
            _ => "?2 IS NULL",
        };
        let group = if kind == "skill" { "perk" } else { kind };
        let query = format!(
            "SELECT name,id,properties FROM catalog WHERE kind=?1 AND {filter}
             AND (NOT ?3 OR properties->>'role'='skill') ORDER BY name"
        );
        let mut statement = db.prepare(&query)?;
        let mut rows = if let Some(number) = id {
            statement.query(params![group, number, kind == "skill"])?
        } else {
            statement.query(params![group, selector, kind == "skill"])?
        };
        let mut found = false;
        while let Some(row) = rows.next()? {
            let number: Option<u32> = row.get(1)?;
            let name: String = row.get(0)?;
            write!(
                out,
                "{}\t{name}",
                number.map(|v| v.to_string()).unwrap_or_default()
            )?;
            if selector.is_some() {
                write!(out, "\t{}", row.get::<_, String>(2)?)?;
            }
            writeln!(out)?;
            found = true;
        }
        ensure!(found, "no matching catalog entry");
    }
    out.flush()?;
    Ok(())
}
