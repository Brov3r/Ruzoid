//! Resolves west-facing road spaces from the same data at build time and startup.

/// Locates the closest verified parking center within 48 tiles of the ground `spawn`.
///
/// Candidates have already passed the nine-by-four clearance check. Equal
/// distances favor the first site in coordinate order. An invalid position,
/// a different floor or a distant site leaves the world without a new car.
/// Dynamic occupancy must still be checked by the owner before installation.
///
/// # Examples
///
/// ```
/// use world::vehicles::geometry::{parking_near, MULDRAUGH_POSITION};
/// assert_eq!(parking_near([10770, 10271, 0]), Some(MULDRAUGH_POSITION));
/// assert_eq!(parking_near([0, 0, 0]), None);
/// ```
pub fn parking_near([x, y, z]: [i32; 3]) -> Option<[f32; 3]> {
    if z != 0 {
        return None;
    }
    let (x, y) = (u16::try_from(x).ok()?, u16::try_from(y).ok()?);
    let (rows, []) = include_bytes!("../../data/road-sites.bin").as_chunks::<4>() else {
        return None;
    };
    rows.iter()
        .filter_map(|&[a, b, c, d]| {
            let (cx, cy) = (u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]));
            let distance = u64::from(cx.abs_diff(x)).pow(2) + u64::from(cy.abs_diff(y)).pow(2);
            (distance <= 48 * 48).then_some((distance, cx, cy))
        })
        .min()
        .map(|(_, cx, cy)| [f32::from(cx) + 0.5, f32::from(cy) + 0.125, 0.0])
}
