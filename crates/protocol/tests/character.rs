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
