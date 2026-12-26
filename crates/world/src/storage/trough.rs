//! Passive map declarations for troughs without runtime inventory rights.

use super::prefix;

/// Sorted six-byte map object keys followed by owner offsets or a role code.
static ROWS: &[[u8; 8]] = include_bytes!("../../data/troughs.bin").as_chunks::<8>().0;

/// Role of one declared trough object in the base map. See [trough()].
///
/// These roles do not indicate whether a container exists at runtime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trough {
    /// Standalone typed object or final sprite of a typed grid.
    Owner,
    /// A grid member with one verified owner on the same level.
    Linked {
        /// Owner coordinates in world tiles.
        square: [i32; 3],
        /// Zero-based index of the owner in that square.
        object: i16,
    },
    /// The sprite declares a trough without declaring a feeding trough class.
    Untyped,
    /// A typed grid member has no single matching owner in the base map.
    Unresolved,
}

/// Resolves a passive trough by exact `square` and zero-based `object` index.
///
/// Returns no role for invalid coordinates or an absent declaration. Even
/// a verified link grants no access through [super::lookup]. A fluid or
/// dynamic construction state cannot be inferred from a sprite declaration.
///
/// # Examples
///
/// ```
/// use world::storage::{Trough, lookup, trough};
/// let square = [32, 9439, 0];
/// assert_eq!(trough(square, 1), Some(Trough::Owner));
/// assert!(lookup(square, 1, 0).is_none());
/// ```
pub fn trough(square: [i32; 3], object: i16) -> Option<Trough> {
    let [a, b, c, d, z] = prefix(square)?;
    let key = [a, b, c, d, z, u8::try_from(object).ok()?];
    let i = ROWS.binary_search_by(|row| row[..6].cmp(&key)).ok()?;
    Some(match *ROWS.get(i)? {
        [.., 0, 0] => Trough::Owner,
        [.., 254, 254] => Trough::Untyped,
        [.., dx @ 0..=127, dy @ 0..=127] => {
            let [x, y, z] = square;
            let owner = [x + i32::from(dx), y + i32::from(dy), z];
            let Some(target) = prefix(owner) else {
                return Some(Trough::Unresolved);
            };
            let i = ROWS.partition_point(|row| row[..5] < target[..]);
            match ROWS.get(i) {
                Some(row @ [_, _, _, _, _, index, 0, 0])
                    if row[..5] == target
                        && ROWS.get(i + 1).is_none_or(|next| next[..5] != target) =>
                {
                    Trough::Linked {
                        square: owner,
                        object: i16::from(*index),
                    }
                }
                _ => Trough::Unresolved,
            }
        }
        _ => Trough::Unresolved,
    })
}
