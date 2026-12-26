//! Independent checks on the catalog projection used for admission.

use super::*;

/// Diagnostics can identify recorded actions without reflecting submitted text.
///
/// # Errors
///
/// Propagates failure to create a malformed catalog in memory.
///
/// # Panics
///
/// Fails on an unknown label leak, an invalid identifier or a missing client action.
#[test]
fn action_diagnostics() -> anyhow::Result<()> {
    let actions = &crate::test_registry::registry().actions;
    assert_eq!(actions.keys.len(), 207);
    for name in ["ISSmashWindow", "ISFitnessAction", "ISOpenCloseCurtain"] {
        assert_eq!(actions.label(name), name);
    }
    for untrusted in ["isfitnessaction", "ISSmashWindow\n", "noncatalog_value", ""] {
        assert_eq!(actions.label(untrusted), "Other");
    }
    let db = Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE catalog(kind TEXT, name TEXT)")?;
    db.execute("INSERT INTO catalog VALUES('action', ?1)", ["bad\nname"])?;
    assert!(ActionNames::load(&db).is_err());
    Ok(())
}

/// Confirms stable world IDs without extending the playable allowlist.
///
/// # Errors
///
/// Propagates initialization errors for the compatibility prefix.
///
/// # Panics
///
/// Fails on a shifted key, missing version or accidental editor grant.
#[test]
fn persistent_prefix() -> anyhow::Result<()> {
    let registry = crate::test_registry::registry().dictionary();
    let (keys, definitions) = crate::wardrobe::world_dictionary()?;
    assert_eq!(&registry.items[..55], keys);
    assert_eq!(registry.items[139], "Axe");
    assert_eq!(registry.items[5092], "x8Scope");
    assert_eq!(registry.entities[0], "Advanced_Forge");
    assert_eq!(registry.entities[218], "Wooden_Windows");
    assert!(registry.objects.iter().any(|key| key == "CrackGrass"));
    assert!(
        registry
            .sprites
            .contains(&("Piano".to_owned(), -4431987416198468729))
    );
    assert!(
        registry
            .overlays
            .contains(&("Drying_Rack".to_owned(), 4705895216764091590))
    );
    assert!(!definitions.clothing.contains_key("Axe"));
    Ok(())
}

/// Rejects gaps, mixed ranges and retired assignments before the wire can renumber them.
///
/// # Errors
///
/// Propagates SQL errors setting up isolated candidate registers.
///
/// # Panics
///
/// Fails if a bad assignment reaches encoding or is diagnosed only as a count mismatch.
#[test]
fn incompatible_id_layouts() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE catalog(kind TEXT,name TEXT,id INTEGER,properties TEXT)")?;
    for (kind, name, id, reason) in [
        ("item", "Base.Example", 1, "non-contiguous"),
        ("item", "Mod.Example", 0, "invalid Base"),
        ("retired_item", "Base.Example", 0, "unsupported"),
    ] {
        db.execute("DELETE FROM catalog", [])?;
        db.execute(
            "INSERT INTO catalog VALUES(?,?,?,'{}')",
            rusqlite::params![kind, name, id],
        )?;
        let err = Registry::load(&db).err().unwrap();
        assert!(err.to_string().contains(reason));
    }
    db.execute_batch(
        "DELETE FROM catalog;
        INSERT INTO catalog VALUES('entity','Base.A',0,'{}'),('item','Base.B',1,'{}')",
    )?;
    let err = Registry::load(&db).err().unwrap();
    assert!(err.to_string().contains("unsupported"));
    Ok(())
}
