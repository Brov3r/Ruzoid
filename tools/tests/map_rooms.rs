//! Local room geometry tests independent of all game data.

use super::*;

/// Verifies that clipped cells and exclusions cannot disguise an indoor side.
///
/// # Errors
///
/// Propagates an unexpected synthetic header rejection.
///
/// # Panics
///
/// Fails on an interior from the wrong floor, an exterior rectangle or an
/// unbounded scan.
#[test]
fn cross_cell_interiors_and_exterior_exclusions() -> Result<()> {
    let mut src = b"LOTH".to_vec();
    for n in [1i32, 0, 8, 8, -2, 1, 3] {
        src.extend(n.to_le_bytes());
    }
    for (name, z) in [
        (b"room\n".as_slice(), -2i32),
        (b"EmPtYoUTside\n", 0),
        (b"room\n", -2),
    ] {
        src.extend(name);
        for n in [z, 1, -1, 255, 2, 2, 0] {
            src.extend(n.to_le_bytes());
        }
    }
    let mut rooms = HashSet::new();
    let mut budget = 12;
    extend(&src, [1, 1], &mut rooms, &mut budget)?;
    assert_eq!(budget, 0);
    assert_eq!(
        rooms,
        HashSet::from([
            [0, 255, 1, 255, 254],
            [0, 255, 2, 0, 254],
            [1, 0, 1, 255, 254],
            [1, 0, 2, 0, 254],
        ])
    );
    assert!(extend(&src, [1, 1], &mut rooms, &mut budget).is_err());
    assert!(extend(&src, [0, 0], &mut rooms, &mut 12).is_err());
    src.pop();
    assert!(extend(&src, [1, 1], &mut rooms, &mut 12).is_err());
    Ok(())
}
