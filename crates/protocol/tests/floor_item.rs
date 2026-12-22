//! World inventory item creation on the reliable ordered transfer stream.

mod coverage;

use protocol::{
    equipment::{Container, Item, ItemId, Packet, Phase, Source},
    login::Error,
    objects::{Square, floor_item, reindex_floor},
};

/// The item removed by the transfer reappears on the same square in M2339.
///
/// # Errors
///
/// Propagates failure to parse M2330, convert its floor or encode the world object.
///
/// # Panics
///
/// Fails on an unexpected transfer shape or a difference from the sanitized M2339 record.
#[test]
fn drop_preserves_transaction_identity_and_position() -> Result<(), Box<dyn std::error::Error>> {
    let request = include_bytes!("fixtures/equipment/drop.bin");
    let Packet::Transfer {
        phase: Phase::Request,
        item: id,
        from: Container::Inventory(_),
        to: Container::Floor([x, y, z]),
        ..
    } = Packet::decode(request, Source::Client)?
    else {
        panic!("expected an inventory-to-floor request");
    };
    let square = Square {
        x,
        y,
        z: i8::try_from(z)?,
    };
    let item = Item {
        id,
        registry: 17,
        fields: &[0; 113],
    };
    let packet = floor_item(item, square, 3, [0.25, 0.5, 0.0], 12.5)?;
    let expected = include_bytes!("fixtures/objects-floor.bin");
    assert_eq!(packet, expected.as_slice());
    coverage::record(expected);
    Ok(())
}

/// A shorter item in M10679 moves the age and placement fields together.
///
/// # Errors
///
/// Propagates rejection of the supported world item.
///
/// # Panics
///
/// Fails if the image has a fixed item size or omits placement metadata.
#[test]
fn short_world_item() -> Result<(), Error> {
    let square = Square { x: 10, y: 12, z: 0 };
    let item = Item {
        id: ItemId(701),
        registry: 17,
        fields: &[0; 23],
    };
    let packet = floor_item(item, square, 2, [0.125, 0.75, 0.0], 42.25)?;
    let expected = include_bytes!("fixtures/objects-floor-short.bin");
    assert_eq!(packet, expected.as_slice());
    coverage::record(expected);
    Ok(())
}

/// Changing insertion order preserves both captured record sizes and all other fields.
///
/// # Errors
///
/// Propagates failure to reindex a captured world object.
///
/// # Panics
///
/// Fails if another field changes or malformed data is edited.
#[test]
fn replay_after_removal() -> Result<(), Error> {
    for (body, position) in [
        (include_bytes!("fixtures/objects-floor.bin").as_slice(), 170),
        (
            include_bytes!("fixtures/objects-floor-short.bin").as_slice(),
            80,
        ),
    ] {
        let mut replay = body.to_vec();
        reindex_floor(&mut replay, 1)?;
        assert_eq!(&replay[..position], &body[..position]);
        assert_eq!(&replay[position..position + 4], &1_i32.to_be_bytes());
        assert_eq!(&replay[position + 4..], &body[position + 4..]);
        for end in 0..body.len() {
            let mut short = body[..end].to_vec();
            assert!(reindex_floor(&mut short, 0).is_err());
            assert_eq!(short, &body[..end]);
        }
        assert!(reindex_floor(&mut [body, &[0]].concat(), 0).is_err());
        assert!(reindex_floor(&mut replay, -1).is_err());
        for offset in [2, 4, 25, position - 13, position + 5] {
            let mut malformed = body.to_vec();
            malformed[offset] ^= 1;
            let before = malformed.clone();
            assert!(reindex_floor(&mut malformed, 0).is_err());
            assert_eq!(before, malformed);
        }
    }
    Ok(())
}

/// Invalid item headers, sizes and placement values cannot produce floor updates.
///
/// # Panics
///
/// Fails if invalid state is serialized or a bounded nonempty suffix changes.
#[test]
fn reject_invalid_item_or_placement() {
    let square = Square { x: 10, y: 12, z: 0 };
    let item = Item {
        id: ItemId(700),
        registry: 17,
        fields: &[1; 4089],
    };
    let encoded = floor_item(item, square, 0, [0.5; 3], 0.0).unwrap();
    assert_eq!(&encoded[36..36 + 4089], item.fields);
    for bad in [
        Item {
            id: ItemId(-1),
            ..item
        },
        Item {
            registry: -1,
            ..item
        },
        Item {
            fields: &[],
            ..item
        },
        Item {
            fields: &[0; 4090],
            ..item
        },
    ] {
        assert!(floor_item(bad, square, 0, [0.5; 3], 1.0).is_err());
    }
    for offset in [[-0.1, 0.0, 0.0], [0.0, 1.1, 0.0], [0.0, 0.0, f32::NAN]] {
        assert!(floor_item(item, square, 0, offset, 1.0).is_err());
    }
    for age in [-1.0, f64::NAN, f64::INFINITY] {
        assert!(floor_item(item, square, 0, [0.5; 3], age).is_err());
    }
    assert!(floor_item(item, square, -1, [0.5; 3], 1.0).is_err());
    assert!(floor_item(item, Square { z: 32, ..square }, 0, [0.5; 3], 1.0).is_err());
}
