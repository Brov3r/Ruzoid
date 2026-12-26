//! Independent A672 reference slices for server-created characters.
use protocol::{
    character::{Benefits, Definitions, created, initial},
    create::CreatePlayer,
    login::Error,
};

/// Returns the clothing metadata exercised by the anonymous A670 input.
fn catalog() -> Definitions {
    let mut defs = Definitions::default();
    defs.professions
        .insert("base:unemployed".into(), Benefits::default());
    for (name, id, asset, slot) in [
        ("Belt2", 2463, "Belt", "base:belt"),
        ("Tshirt_PoloTINT", 3433, "Tshirt_PoloTINT", "base:tshirt"),
        ("Socks_Long", 4610, "Socks_Long", "base:socks"),
        ("Shoes_TrainerTINT", 688, "Shoes_TrainerTINT", "base:shoes"),
        ("Skirt_Long", 4415, "Skirt_Long", "base:longskirt"),
    ] {
        defs.clothing
            .insert(name.into(), (id, asset.into(), slot.into()));
    }
    defs
}

/// A new character reproduces independently captured health and equipment fields.
///
/// # Errors
///
/// Propagates an invalid sanitized request or failure to serialize it.
///
/// # Panics
///
/// Fails on an incorrect body layout, wrong appearance, misplaced thermal
/// nodes or reliance on the official server's extra ID card and key ring.
#[test]
fn fresh_player() -> Result<(), Error> {
    let request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    let player = initial(&request, [100.5, 200.5, 1.0], &catalog())?;
    let message = created(&player)?;
    assert_eq!(
        &message[..32],
        include_bytes!("fixtures/created-header.bin")
    );
    assert_eq!(&message[4..], player);
    assert_eq!(&player[133..222], request.visual);
    assert_eq!(&player[229..231], &5i16.to_be_bytes());
    let mut belt = player[231..295].to_vec();
    assert_ne!(&belt[11..15], &[0; 4]);
    belt[11..15].fill(0);
    assert_eq!(&belt, include_bytes!("fixtures/created-belt.bin"));
    // The optional ID card and key ring occupied 237 bytes in the original save.
    assert_eq!(player.len(), 3661 - 237);
    assert_eq!(
        &player[619..818],
        include_bytes!("fixtures/created-stats.bin")
    );
    assert_eq!(
        &player[2306..2425],
        include_bytes!("fixtures/created-thermal.bin")
    );
    assert_eq!(
        &player[3065..3264],
        include_bytes!("fixtures/created-skills.bin")
    );
    assert_eq!(
        &player[3264..],
        include_bytes!("fixtures/created-equipment.bin")
    );
    Ok(())
}

/// Checks independent save and ID 28 encodings for repeated completions.
///
/// # Errors
///
/// Propagates valid profile, clock and history failures.
///
/// # Panics
///
/// Fails on count inflation, timestamp rollback, noncanonical data,
/// altered kill count or acceptance of a duplicate, truncated or oversized table.
#[test]
fn surviving_crafts() -> Result<(), Error> {
    use protocol::{character::Inventory, connected::OnlineId};
    let request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    let definitions = catalog();
    let original = initial(&request, [100.5, 200.5, 1.0], &definitions)?;
    let load = |bytes: &[u8]| Inventory::from_character(bytes, &definitions);
    let mut inventory = load(&original)?;
    assert!(inventory.sync_crafts(OnlineId(4)).is_err());
    assert!(inventory.record_craft("Base.RipClothing", 1.0).is_err());
    assert_eq!(inventory.to_character()?, original);
    inventory.record_craft("RipClothing", 0.125)?;
    inventory.record_craft("RipClothing", 0.375)?;
    inventory.set_hours_survived(0.5)?;
    for bad in [-1.0, -0.0, 0.25, f64::NAN, f64::INFINITY] {
        assert!(inventory.record_craft("RipClothing", bad).is_err());
    }
    let mut expected = original.clone();
    // A672's 3488-byte offset minus its omitted 237-byte starting items.
    expected[3251..3259].copy_from_slice(&0.5_f64.to_be_bytes());
    let base = expected.len();
    expected[base - 4..].copy_from_slice(&1_i32.to_be_bytes());
    expected.extend(11_i32.to_be_bytes());
    for letter in b"RipClothing" {
        expected.extend([0, *letter]);
    }
    expected.extend(2_i32.to_be_bytes());
    expected.extend(0.375_f64.to_be_bytes());
    assert_eq!(inventory.to_character()?, expected);
    let restored = load(&expected)?;
    assert_eq!(restored.hours_survived(), 0.5);
    let mut wire = vec![0x86, 0, 28, 0, 4, 0x40, 0, 0, 0, 1, 0, 11];
    wire.extend(b"RipClothing");
    wire.extend(2_i32.to_be_bytes());
    wire.extend(0.375_f64.to_be_bytes());
    assert_eq!(restored.sync_crafts(OnlineId(4))?, wire);
    assert!(restored.sync_crafts(OnlineId(1024)).is_err());
    for n in base..expected.len() {
        assert!(load(&expected[..n]).is_err());
    }
    for offset in [
        3251,
        3259,
        base - 4,
        base,
        base + 4,
        expected.len() - 12,
        expected.len() - 8,
    ] {
        let mut bad = expected.clone();
        bad[offset] = 0xff;
        assert!(load(&bad).is_err());
    }
    let mut duplicate = expected.clone();
    duplicate[base - 4..base].copy_from_slice(&2_i32.to_be_bytes());
    duplicate.extend(&expected[base..]);
    assert!(load(&duplicate).is_err());
    let mut future = expected.clone();
    future[expected.len() - 8..].copy_from_slice(&0.75_f64.to_be_bytes());
    assert!(load(&future).is_err());
    expected.push(0);
    assert!(load(&expected).is_err());
    Ok(())
}

/// Only trusted definitions grant skills and recipes. Invalid data fails closed.
///
/// # Errors
///
/// Propagates decoding or serialization failures for valid editor input.
///
/// # Panics
///
/// Fails on a granted client perk, missing recipe, invalid spawn or unsupported gear.
#[test]
fn server_authority() -> Result<(), Error> {
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    let mut defs = catalog();
    let position = [1.5, 2.5, 0.0];
    request.boosts.push(("InjectedPerk", 10));
    request.traits.push("base:athletic");
    assert_eq!(initial(&request, position, &defs), Err(Error::Field));
    defs.traits.insert(
        "base:athletic".into(),
        Benefits {
            boosts: vec![("Fitness".into(), 4)],
            recipes: vec!["SyntheticRecipe".into()],
        },
    );
    let body = initial(&request, position, &defs)?;
    assert!(
        !body
            .windows(b"InjectedPerk".len())
            .any(|s| s == b"InjectedPerk")
    );
    assert!(
        body.windows(b"SyntheticRecipe".len())
            .any(|s| s == b"SyntheticRecipe")
    );
    assert!(body.windows(11).any(|s| s == b"Fitness\0\0\0\x09"));
    assert!(initial(&request, [f32::NAN, 0.0, 0.0], &defs).is_err());
    defs.clothing.remove("Belt2");
    assert_eq!(initial(&request, position, &defs), Err(Error::Field));
    assert_eq!(created(&[]), Err(Error::Length));
    assert_eq!(created(&vec![0; 32769]), Err(Error::Length));
    Ok(())
}
