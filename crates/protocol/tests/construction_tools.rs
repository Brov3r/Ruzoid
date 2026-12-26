//! Version-253 tool state, catalog binding and authenticated hand projections.

use protocol::{
    character::{Benefits, Clothing, ConstructionTool, Definitions, Inventory, initial},
    connected::OnlineId,
    create::CreatePlayer,
    equipment::{Equip, Hand, Hands, ItemId, Source},
};

/// Script keys paired with the expected mechanics and record lengths.
const TOOLS: [(&str, ConstructionTool, u16, usize); 5] = [
    ("Hammer", ConstructionTool::Hammer, 1500, 85),
    ("Crowbar", ConstructionTool::Crowbar, 2000, 44),
    ("Plank", ConstructionTool::Plank, 3000, 40),
    ("Sledgehammer", ConstructionTool::Sledgehammer, 6000, 91),
    ("Sledgehammer2", ConstructionTool::Sledgehammer2, 6000, 92),
];

/// Builds an owner with five condition-ten layers and a synthetic item dictionary.
///
/// # Errors
///
/// Propagates malformed editor data, dictionary, save and inventory errors.
fn owner() -> Result<(Inventory, Definitions), Box<dyn std::error::Error>> {
    let mut request = CreatePlayer::decode(include_bytes!("fixtures/create-player.bin"))?;
    let mut defs = Definitions::default();
    defs.professions
        .insert(request.profession.to_owned(), Benefits::default());
    for (index, item) in request.worn.iter_mut().enumerate() {
        // The captured ID 18 has five undamaged condition-ten layers.
        if item.kind.starts_with("Shoes_") {
            item.kind = "Glasses_Reading";
            item.location = "base:eyes";
        }
        let asset = if item.kind == "Belt2" {
            "Belt"
        } else {
            item.kind
        };
        defs.clothing.insert(
            item.kind.into(),
            (i16::try_from(index)?, asset.into(), item.location.into()),
        );
    }
    for (id, (key, ..)) in (80_i16..).zip(TOOLS) {
        defs.clothing
            .insert(key.into(), (id, String::new(), String::new()));
    }
    let save = initial(&request, [1.5, 2.5, 0.0], &defs)?;
    Ok((Inventory::from_character(&save, &defs)?, defs))
}

/// Checks all five field profiles with dictionary IDs unrelated to the shipped snapshot.
///
/// # Errors
///
/// Propagates valid record construction, save and inventory errors.
///
/// # Panics
///
/// Fails on a wrong mask, noncanonical field, ambiguous type or simple-item alias.
#[test]
fn canonical_weapon_records() -> Result<(), Box<dyn std::error::Error>> {
    let (_, mut defs) = owner()?;
    for (id, (key, tool, weight, size)) in (80_i16..).zip(TOOLS) {
        assert!(
            Definitions::default()
                .register_plain(key, id, weight)
                .is_err()
        );
        let item = Clothing::loot(ItemId(700), key, &defs)?;
        let bytes = item.record();
        assert_eq!(bytes.len(), size, "{key}");
        assert_eq!(&bytes[..2], &id.to_be_bytes());
        assert_eq!(&bytes[2..8], &[255, 0, 0, 2, 188, 64]);
        let headed = matches!(
            tool,
            ConstructionTool::Hammer
                | ConstructionTool::Sledgehammer
                | ConstructionTool::Sledgehammer2
        );
        assert_eq!(
            &bytes[8..16],
            &[if headed { 6 } else { 2 }, 0, 32, 0, 0, 0, 0, 0]
        );
        let mask = if tool == ConstructionTool::Plank {
            size - 24
        } else {
            size - 28
        };
        if headed {
            assert_eq!(&bytes[16..26], &[2, 0, 0, 0, 15, 0, 1, 8, 0, 2]);
            assert_eq!(&bytes[26..36], &[1, 0, 0, 0, 10, 4, 0, 0, 0, 0]);
            assert_eq!(&bytes[40..44], &[0, 9, 1, 1]);
            assert_eq!(&bytes[46..mask], format!("Base.{key}").as_bytes());
        }
        assert_eq!(
            &bytes[mask..mask + 4],
            &[1, 128, 2, if key == "Plank" { 17 } else { 25 }]
        );
        assert_eq!(&bytes[size - 8..], &[0; 8]);
        let parsed = Clothing::from_record(bytes, &defs)?;
        assert_eq!(parsed.construction_tool(), Some(tool));
        assert_eq!(parsed.weight_milli(), weight);
        assert_eq!(
            parsed.plain_pair_weight_milli(&Clothing::loot(ItemId(701), key, &defs)?),
            None
        );
        for end in 0..size {
            assert!(Clothing::from_record(&bytes[..end], &defs).is_err());
        }
        assert!(Clothing::from_record(&[bytes, &[0]].concat(), &defs).is_err());
        for offset in 7..size {
            let mut altered = bytes.to_vec();
            altered[offset] ^= 1;
            assert!(
                Clothing::from_record(&altered, &defs).is_err(),
                "{key} at {offset}"
            );
        }
        defs.clothing
            .insert("Alias".into(), (id, String::new(), String::new()));
        assert!(Clothing::from_record(bytes, &defs).is_err());
        defs.clothing.remove("Alias");
    }
    Ok(())
}

/// Exercises authenticated hand selection, save restoration and full ID 18 equality.
///
/// # Errors
///
/// Propagates valid editor, inventory, hand and layer codec errors.
///
/// # Panics
///
/// Fails on open ownership, invalid grips, lost records, changed layers or wrong aliases.
#[test]
fn tool_grips_and_replication() -> Result<(), Box<dyn std::error::Error>> {
    let (inventory, defs) = owner()?;
    let actor = OnlineId(4);
    let id = ItemId(700);
    let mut combined = *include_bytes!("fixtures/equipment/hand-both.bin");
    combined[99] = 1;
    assert!(inventory.equip_request(&combined, actor).is_err());
    assert!(Equip::decode(&combined, actor).is_err());
    for (key, tool, ..) in TOOLS {
        let mut initial = inventory.clone();
        initial.insert(Clothing::loot(id, key, &defs)?)?;
        assert!(!initial.can_wear(id));
        assert!(initial.set_worn(id, true).is_err());
        let shared = tool != ConstructionTool::Hammer;
        let single = !matches!(
            tool,
            ConstructionTool::Sledgehammer | ConstructionTool::Sledgehammer2
        );
        for (body, hand, legal) in [
            (
                include_bytes!("fixtures/equipment/hand-primary.bin"),
                Hand::Primary,
                single,
            ),
            (
                include_bytes!("fixtures/equipment/hand-secondary.bin"),
                Hand::Secondary,
                single,
            ),
            (
                include_bytes!("fixtures/equipment/hand-both.bin"),
                Hand::Both,
                shared,
            ),
            (&combined, Hand::Both, shared),
        ] {
            let mut inv = initial.clone();
            assert!(inv.equip_request(body, OnlineId(0)).is_err());
            assert!(inv.equip_request(&body[..128], actor).is_err());
            assert!(
                inv.equip_request(&[body.as_slice(), &[0]].concat(), actor)
                    .is_err()
            );
            if !legal {
                assert!(inv.equip_request(body, actor).is_err());
                assert!(inv.equip(id, hand).is_err());
                assert_eq!(inv.to_character()?, initial.to_character()?);
                continue;
            }
            let request = inv.equip_request(body, actor)?;
            assert_eq!((request.item, request.hand), (id, hand));
            assert!(inv.equip(id, hand)?);
            let restored = Inventory::from_character(&inv.to_character()?, &defs)?;
            assert_eq!(restored.hand_ids(), inv.hand_ids());
            let state = restored.sync_hands(actor)?;
            assert_eq!(restored.sync_public_hands(actor)?, state);
            let Hands::State {
                player,
                primary,
                secondary,
            } = Hands::decode(&state, Source::Server)?
            else {
                panic!("expected authoritative hand state");
            };
            assert_eq!(player, actor);
            let expected = restored.get(id).unwrap().item();
            assert!(primary == (hand != Hand::Secondary).then_some(expected));
            assert!(secondary == (hand != Hand::Primary).then_some(expected));
            let mut layers = restored.sync_visuals(OnlineId(0))?;
            assert!(restored.matches_worn_report(&layers)?);
            if hand != Hand::Secondary {
                assert_eq!(
                    layers,
                    include_bytes!("fixtures/equipment/layers-weapon.bin")
                );
                let last = layers.len() - 5;
                layers[last] ^= 1;
                assert!(!restored.matches_worn_report(&layers)?);
            } else {
                assert_eq!(layers, inventory.sync_visuals(OnlineId(0))?);
            }
        }
    }
    Ok(())
}
