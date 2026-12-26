//! Compiles normalized repository data into a portable read-only SQLite image.

use rusqlite::{Connection, MAIN_DB, params};
use std::{error::Error, fs, io::Write, path::Path};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

/// Creates the packed catalog in Cargo's `out` directory without looking for a game.
///
/// The two partial indexes serve reverse lookups and enforce the single
/// append-only world ID space even when a type is retired.
///
/// # Errors
///
/// Rejects a malformed snapshot, inconsistent manifest, invalid IDs or a
/// failed database or archive operation. A failed build never links the image.
pub(super) fn compile(out: &Path) -> Result<(), Box<dyn Error>> {
    let source = fs::read_to_string("catalog.tsv")?;
    let mut db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE catalog(
            kind TEXT NOT NULL CHECK(length(kind)>0),
            name TEXT NOT NULL CHECK(length(name)>0),
            id INTEGER CHECK(id>=0),
            properties TEXT NOT NULL CHECK(json_type(properties)='object'),
            PRIMARY KEY(kind,name),
            CHECK(kind NOT IN ('item','entity','retired_item','retired_entity')
                  OR (id IS NOT NULL AND id<32767))
        ) STRICT, WITHOUT ROWID;",
    )?;
    {
        let mut insert = db.prepare("INSERT INTO catalog VALUES(?,?,?,?)")?;
        for (i, line) in source.lines().enumerate() {
            let mut fields = line.split('\t');
            let (Some(kind), Some(name), Some(number), Some(properties), None) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                return Err(format!("invalid catalog row {}", i + 1).into());
            };
            let id = (!number.is_empty())
                .then(|| number.parse::<u32>())
                .transpose()?;
            insert
                .execute(params![kind, name, id, properties])
                .map_err(|error| format!("catalog line {} ({kind} {name}): {error}", i + 1))?;
        }
    }
    db.execute_batch(
        "CREATE UNIQUE INDEX reverse_id ON catalog(kind,id) WHERE id IS NOT NULL;
         CREATE UNIQUE INDEX world_id ON catalog(id)
             WHERE kind IN ('item','entity','retired_item','retired_entity');
         CREATE VIEW skills AS SELECT name,id,properties FROM catalog
             WHERE kind='perk' AND properties->>'role'='skill';
         CREATE VIEW counts AS SELECT kind,count(*) AS total FROM catalog
             WHERE kind!='build' GROUP BY kind;
         VACUUM;",
    )?;
    let valid: bool = db.query_row(
        "WITH expected AS (
            SELECT key,value FROM catalog,json_each(properties,'$.counts') WHERE kind='build'
         )
         SELECT (SELECT count(*) FROM catalog WHERE kind='build')=1
           AND NOT EXISTS (SELECT * FROM counts EXCEPT SELECT * FROM expected)
           AND NOT EXISTS (SELECT * FROM expected EXCEPT SELECT * FROM counts)
           AND (SELECT count(*)=max(id)+1 FROM catalog
                WHERE kind IN ('item','entity','retired_item','retired_entity'))
           AND NOT EXISTS (SELECT 1 FROM catalog WHERE kind IN ('tile','perk') AND id IS NULL)",
        [],
        |row| row.get(0),
    )?;
    if !valid {
        return Err("catalog manifest or registry mismatch".into());
    }
    let image = db.serialize(MAIN_DB)?;
    let mut zip = ZipWriter::new(fs::File::create(out.join("catalog.zip"))?);
    zip.start_file(
        "catalog.sqlite3",
        SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(Some(9)),
    )?;
    zip.write_all(&image)?;
    zip.finish()?;
    Ok(())
}
