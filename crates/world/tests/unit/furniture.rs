//! Exclusive furniture ownership, replay and restart checks.
use super::*;

/// A base cardboard box standing alone on a floor.
const BOX: Address = Address {
    square: [10608, 9964, 1],
    object: 1,
};
/// A neighboring floor without base furniture.
const FLOOR: Address = Address {
    square: [10609, 9964, 1],
    object: 1,
};
/// Authenticated account and a server-issued inventory identity.
const ITEM: Package = Package {
    owner: PlayerId(2),
    item: 700,
};

/// Exercises pickup, placement, restart and return to the original address.
///
/// # Panics
///
/// Fails on duplicated, re-created, stale or incorrectly owned objects.
#[test]
fn exclusive_locations() {
    let mut layout = Layout::default();
    let source = layout.at(BOX).unwrap();
    assert_eq!(sprite(BOX), Some(95250));
    for contents in [&[][..], &[None], &[Some(1)], &[Some(0), Some(0)]] {
        assert_eq!(layout.pick_up(source, ITEM, contents), Err(Error::Contents));
    }
    let carried = layout.pick_up(source, ITEM, &[Some(0)]).unwrap();
    assert!(layout.pick_up(source, ITEM, &[Some(0)]).is_err());
    let mut layout = Layout::default();
    layout.restore(carried).unwrap();
    assert!(layout.at(BOX).is_none());
    assert!(
        layout
            .place(
                carried,
                Package {
                    owner: PlayerId(3),
                    ..ITEM
                },
                FLOOR
            )
            .is_err()
    );
    assert!(
        layout
            .place(carried, ITEM, Address { object: 2, ..FLOOR })
            .is_err()
    );
    let placed = layout.place(carried, ITEM, FLOOR).unwrap();
    assert!(layout.held(ITEM).is_none());
    assert!(layout.place(carried, ITEM, BOX).is_err());
    let mut layout = Layout::default();
    layout.restore(placed).unwrap();
    assert_eq!(layout.at(FLOOR), Some(placed));
    assert!(layout.at(BOX).is_none());
    let again = layout.pick_up(placed, ITEM, &[Some(0)]).unwrap();
    let home = layout.place(again, ITEM, BOX).unwrap();
    assert_eq!(home.version, 4);
    assert!(layout.pick_up(source, ITEM, &[Some(0)]).is_err());
    assert_eq!(layout.at(BOX), Some(home));
    assert_eq!(layout.changes().count(), 1);
}

/// Every supported origin has one known storage object, distinct from clear floors.
///
/// # Panics
///
/// Fails on invalid metadata, a duplicate address or unsupported capacity.
#[test]
fn carton_tiles() {
    assert_eq!(
        include_bytes!("../../data/cartons.bin").len(),
        TILES.len() * 6
    );
    assert!(TILES.windows(2).all(|p| p[0][..5] < p[1][..5]));
    for &[a, b, c, d, z, kind] in TILES {
        let square = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        if kind == 0 {
            assert!(!storage::occupied(square));
        } else {
            assert!(kind <= 4);
            assert_eq!(storage::lookup(square, 1, 0).unwrap().capacity, 25);
            assert!(storage::single(square, 1));
        }
    }
}
