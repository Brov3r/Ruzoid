//! Small address-only indexes generated from room geometry and tile properties.

/// Returns whether `position` stands on a verified interior carpet, wood or tile floor.
///
/// The floor must be integral and signed. The sorted runs use the wire byte
/// representation of the floor, followed by Y, then the first X of a horizontal
/// span. Lookup is allocation free after [crate::storage::prepare].
///
/// # Examples
///
/// ```
/// use world::geometry::indoor_floor;
/// assert!(indoor_floor([10770.5,10271.5,0.0]));
/// assert!(!indoor_floor([11307.0,6668.0,0.0]));
/// ```
pub fn indoor_floor(position: [f32; 3]) -> bool {
    if !crate::simulation::valid_position(position) || position[2].fract() != 0.0 {
        return false;
    }
    let [x, y, z] = position.map(f32::floor);
    let floor = z.rem_euclid(256.);
    let Some(catalog) = crate::storage::catalog() else {
        return false;
    };
    let rows = &catalog.runs;
    let end = rows.partition_point(|&[level, a, b, c, d, _]| {
        (
            f32::from(level),
            f32::from(u16::from_be_bytes([a, b])),
            f32::from(u16::from_be_bytes([c, d])),
        ) <= (floor, y, x)
    });
    let Some(&[level, a, b, c, d, extent]) = end.checked_sub(1).and_then(|i| rows.get(i)) else {
        return false;
    };
    floor == f32::from(level)
        && y == f32::from(u16::from_be_bytes([a, b]))
        && x <= f32::from(u16::from_be_bytes([c, d])) + f32::from(extent)
}

/// Iterates the tile, object index and lighting sheet variant of each independent lamp.
///
/// The caller checks the adjacent support and catalog properties before publication.
///
/// # Examples
///
/// ```
/// let mut fixtures=world::geometry::table_lamps();
/// assert!(fixtures.any(|(square,index,variant)|square==[10772,10274,0] && index==3 && variant==10));
/// ```
pub fn table_lamps() -> impl Iterator<Item = ([i32; 3], i16, u8)> {
    /// Every lamp has a five-byte address, a support-relative ordinal and a variant.
    const RECORDS: &[u8] = include_bytes!("../../data/table-lamps.bin");
    const {
        assert!(!RECORDS.is_empty() && RECORDS.len().is_multiple_of(7));
    }
    RECORDS
        .as_chunks::<7>()
        .0
        .iter()
        .map(|&[a, b, c, d, z, index, variant]| {
            (
                [
                    i32::from(u16::from_be_bytes([a, b])),
                    i32::from(u16::from_be_bytes([c, d])),
                    i32::from(i8::from_be_bytes([z])),
                ],
                i16::from(index),
                variant,
            )
        })
}
