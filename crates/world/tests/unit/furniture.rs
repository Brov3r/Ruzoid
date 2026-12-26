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

/// Replays both street locations from V600 and V1158 against the embedded map.
///
/// # Panics
///
/// Fails if a road marking changes the object index, a stack is admitted,
/// or missing and nonempty contents can authorize a move.
#[test]
fn street_cartons_require_explored_empty_contents() {
    for (square, expected, clear) in [
        ([15438, 2908, 0], 95249, [15439, 2908, 0]),
        ([15443, 2907, 0], 95251, [15444, 2907, 0]),
    ] {
        let origin = Address { square, object: 1 };
        assert_eq!(sprite(origin), Some(expected));
        assert_eq!(
            sprite(Address {
                object: 2,
                ..origin
            }),
            None
        );
        let mut layout = Layout::default();
        let source = layout.at(origin).unwrap();
        for contents in [[None], [Some(1)]] {
            assert_eq!(
                layout.pick_up(source, ITEM, &contents),
                Err(Error::Contents)
            );
        }
        let held = layout.pick_up(source, ITEM, &[Some(0)]).unwrap();
        let stack = Address {
            square: [15439, 2907, 0],
            object: 1,
        };
        assert_eq!(layout.place(held, ITEM, stack), Err(Error::Occupied));
        let target = Address {
            square: clear,
            object: 1,
        };
        let placed = layout.place(held, ITEM, target).unwrap();
        assert_eq!(placed.origin, origin);
        assert_eq!(layout.at(target), Some(placed));
    }
}

/// Preserves both stacked street compartments without admitting movable furniture.
///
/// # Panics
///
/// Fails if the two slots merge, grant movement or admit an extra container.
#[test]
fn street_stack_keeps_distinct_stationary_slots() {
    let square = [15439, 2907, 0];
    let layout = Layout::default();
    for object in [1, 2] {
        assert_eq!(storage::lookup(square, object, 0).unwrap().capacity, 25);
        assert!(!storage::single(square, object));
        let address = Address { square, object };
        assert_eq!(sprite(address), None);
        let state = layout.at(address).unwrap();
        assert_eq!(state.origin, address);
        assert_eq!(
            layout.preview_pickup(state, ITEM, &[Some(0)]),
            Err(Error::Occupied)
        );
    }
    assert!(storage::lookup(square, 3, 0).is_none());
}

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
    let layout = Layout::default();
    let tiles = &storage::catalog().unwrap().sites;
    assert_eq!(
        tiles.as_flattened(),
        include_bytes!("../../data/cartons.bin")
    );
    assert_eq!(
        include_bytes!("../../data/cartons.bin").len(),
        tiles.len() * 6
    );
    assert!(tiles.windows(2).all(|p| p[0][..5] < p[1][..5]));
    for &[a, b, c, d, z, kind] in tiles {
        let square = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        assert_eq!(layout.blocks_movement(square), matches!(kind, 1..=11));
        if kind == 0 {
            assert!(!storage::occupied(square));
        } else {
            let origin = Address { square, object: 1 };
            let expected = match (kind, sprite(origin)) {
                (1..=4, Some(95248..=95251)) | (5, Some(54307)) => 25,
                (12..=15, Some(95260..=95263)) => 10,
                (6..=7, Some(5136 | 5139)) | (8..=11, Some(193536 | 193537 | 193544 | 193545)) => {
                    32
                }
                _ => panic!("unknown furniture at {square:?}"),
            };
            assert_eq!(storage::lookup(square, 1, 0).unwrap().capacity, expected);
            assert!(storage::single(square, 1));
        }
    }
}

/// Follows a solid carton across pickup, placement and restart.
///
/// # Panics
///
/// Fails if carried furniture blocks a tile or a restored object leaves a ghost.
#[test]
fn movement_follows_committed_placement() {
    let mut layout = Layout::default();
    assert!(layout.blocks_movement(BOX.square));
    assert!(!layout.blocks_movement(FLOOR.square));
    let source = layout.at(BOX).unwrap();
    let held = layout.pick_up(source, ITEM, &[Some(0)]).unwrap();
    assert!(layout.reserved(BOX.square));
    assert!(!layout.blocks_movement(BOX.square));
    assert!(!layout.blocks_movement(FLOOR.square));
    let placed = layout.place(held, ITEM, FLOOR).unwrap();
    assert!(layout.blocks_movement(FLOOR.square));
    let mut loaded = Layout::default();
    loaded.restore(placed).unwrap();
    assert!(!loaded.blocks_movement(BOX.square));
    assert!(loaded.blocks_movement(FLOOR.square));
}
