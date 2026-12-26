//! Build 42.23.0 vehicle messages for admitted sessions.
//!
//! The caller resolves the complete request against one world and viewer.
//! See [`requests`] for a captured multi-vehicle example.

use crate::{create::Reader, login::Error, objects::VehicleRequest};

pub mod car;
pub mod doors;
pub mod heater;
pub mod ignition;
pub mod motion;
pub mod seats;
pub mod signals;
pub mod stoplights;
pub mod updates;
pub mod wrecks;

/// Returns up to `N` distinct entries in wire order, consuming all fields of `r`.
///
/// The compact object view and the larger server batch share the same checks.
/// No entry can be observed before the last flag and identifier are validated.
///
/// # Errors
///
/// Rejects an empty, oversized, truncated or padded list, duplicate identifiers,
/// invalid vehicle keys and unsupported flags.
pub(crate) fn batch<const N: usize>(
    r: &mut Reader<'_>,
) -> Result<impl ExactSizeIterator<Item = VehicleRequest> + use<N>, Error> {
    let count = r.count(N)?;
    if count == 0 || r.0.len() != count * 4 {
        return Err(Error::Length);
    }
    let first = VehicleRequest::read(r)?;
    let mut entries = [first; N];
    for index in 1..count {
        let request = VehicleRequest::read(r)?;
        let (seen, free) = entries.split_at_mut_checked(index).ok_or(Error::Length)?;
        if seen.iter().any(|entry| entry.id == request.id) {
            return Err(Error::Index);
        }
        *free.first_mut().ok_or(Error::Length)? = request;
    }
    Ok(entries.into_iter().take(count))
}

/// Returns validated vehicle queries from a complete client ID 68 `body`.
///
/// The iterator owns a fixed-size buffer and preserves the request order.
/// The limit of 32 bounds work per envelope independently of the session budget.
///
/// # Errors
///
/// Rejects other messages, counts outside 1 through 32, incorrect framing,
/// unknown flags, repeated vehicles and identifiers outside 0 through 32,766.
///
/// # Examples
///
/// ```
/// use protocol::vehicles::requests;
/// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
///     "/tests/fixtures/vehicles/three-probes.bin"));
/// let ids = requests(body)?.map(|request| request.id.0).collect::<Vec<_>>();
/// assert_eq!(ids, [247, 255, 254]);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn requests(
    body: &[u8],
) -> Result<impl ExactSizeIterator<Item = VehicleRequest> + use<>, Error> {
    let [0x86, 0, 68, fields @ ..] = body else {
        return Err(Error::Message);
    };
    batch::<32>(&mut Reader(fields))
}
