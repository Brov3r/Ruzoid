//! Placement invariants independent of source coordinates and gameplay policy.

use super::*;

/// Constructs one synthetic layer using the TDEF property reader.
///
/// # Panics
///
/// Fails if a test property cannot be parsed.
fn layer(keys: &[&str]) -> Tile {
    let mut tile = Tile::default();
    for key in keys {
        tile.property(key, "").unwrap();
    }
    tile
}

/// Compares every source layer in `parts` with its final `expected` position.
///
/// # Panics
///
/// Fails on a rejected stack, an unexpected ordinal or an invented extra slot.
fn check(parts: &[Tile], expected: &[Option<u8>]) {
    let order = resolve(parts).unwrap();
    assert_eq!(parts.len(), expected.len());
    assert_eq!(order.ordinal(parts.len()), None);
    assert_eq!(order.0.len(), expected.iter().flatten().count());
    for (layer, &slot) in expected.iter().enumerate() {
        assert_eq!(order.ordinal(layer), slot, "layer {layer}");
    }
}

/// A late cut advances the last door and a container following it.
///
/// # Panics
///
/// Fails if an earlier door moves, or a switch or frame is miscounted.
#[test]
fn shared_stack() {
    check(
        &[
            layer(&["solidfloor", "diamondFloor"]),
            layer(&["doorW"]),
            layer(&["doorN"]),
            layer(&["CountertopAttach"]),
            layer(&["Countertop"]),
            layer(&["WallW"]),
            layer(&["WindowW"]),
            layer(&["windowW"]),
            layer(&["WallOverlay", "lightswitch", "attachedW"]),
            layer(&["doorFrN"]),
        ],
        &[
            Some(0),
            Some(1),
            Some(4),
            Some(5),
            None,
            Some(2),
            None,
            Some(6),
            Some(7),
            Some(3),
        ],
    );
}

/// Attachment depends on the earlier host, its type and the matching side.
///
/// # Panics
///
/// Fails if a plain cut consumes a frame or if the wrong trim gains a slot.
#[test]
fn decorations_and_frames() {
    check(
        &[
            layer(&["FloorOverlay"]),
            layer(&["WallOverlay", "attachedW"]),
            layer(&["WallSE"]),
            layer(&["WallOverlay", "attachedSE"]),
            layer(&["WallOverlay", "attachedW"]),
            layer(&["cutN"]),
            layer(&["WindowN"]),
            layer(&["WallOverlay", "attachedN"]),
            layer(&["windowW"]),
            layer(&["WallOverlay", "attachedW"]),
            layer(&["Countertop"]),
        ],
        &[
            None,
            Some(0),
            Some(1),
            None,
            Some(2),
            Some(3),
            Some(4),
            None,
            Some(5),
            None,
            Some(6),
        ],
    );
}

/// Replaced or unresolved layers cannot displace an object accidentally.
///
/// # Panics
///
/// Fails on a wrong tree, floor or old layer alias.
#[test]
fn replacements() {
    let mut natural = layer(&["solidfloor", "diamondFloor"]);
    natural.order.sheet("blends_natural_01");
    let mut tree = layer(&["tree"]);
    tree.order.sheet("vegetation_trees_01");
    let mut absent = Tile::default();
    absent.order.missing = true;
    check(
        &[
            layer(&["solidfloor", "diamondFloor"]),
            tree,
            layer(&["doorW"]),
            natural,
            layer(&["solidfloor", "diamondFloor", "transparentFloor"]),
            tree,
            absent,
            Tile::default(),
            tree,
        ],
        &[
            None,
            None,
            Some(1),
            Some(0),
            Some(2),
            None,
            None,
            Some(3),
            Some(4),
        ],
    );
}

/// Bounds apply separately to input layers and surviving objects.
///
/// # Panics
///
/// Fails if index 127 is unusable, index 128 escapes or a stack is oversized.
#[test]
fn signed_address_limits() {
    assert_eq!(
        resolve(&[Tile::default(); 128]).unwrap().ordinal(127),
        Some(127)
    );
    assert!(resolve(&[Tile::default(); 129]).is_none());
    assert!(resolve(&[layer(&["FloorOverlay"]); 255]).is_some());
    assert!(resolve(&[layer(&["FloorOverlay"]); 256]).is_none());
}
