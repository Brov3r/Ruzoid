//! Checked reads shared by the captured datagram and control layouts.

use super::WireError;
use std::net::SocketAddrV4;

/// Advances `input` by exactly `N` bytes and returns the copied field.
///
/// # Errors
///
/// Returns [`WireError::Truncated`] without advancing on short input.
pub(super) fn take<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], WireError> {
    let (field, rest) = input.split_first_chunk().ok_or(WireError::Truncated)?;
    *input = rest;
    Ok(*field)
}

/// Accepts an empty `tail` at a message boundary.
///
/// # Errors
///
/// Returns [`WireError::Trailing`] for any extra bytes.
pub(super) fn finish(tail: &[u8]) -> Result<(), WireError> {
    if tail.is_empty() {
        Ok(())
    } else {
        Err(WireError::Trailing)
    }
}

/// Reads a seven-byte endpoint from `input` and returns its unmasked IPv4 address and BE port.
///
/// # Errors
///
/// Rejects a short field or an unsupported family.
pub(super) fn endpoint(input: &mut &[u8]) -> Result<SocketAddrV4, WireError> {
    let [family, a, b, c, d, hi, lo] = take(input)?;
    if family != 4 {
        return Err(WireError::AddressFamily);
    }
    Ok(SocketAddrV4::new(
        [!a, !b, !c, !d].into(),
        u16::from_be_bytes([hi, lo]),
    ))
}

/// Appends the IPv4 tag, complemented octets and BE port for `addr` to `out`.
pub(super) fn put_endpoint(out: &mut Vec<u8>, addr: SocketAddrV4) {
    out.push(4);
    out.extend(addr.ip().octets().map(|b| !b));
    out.extend(addr.port().to_be_bytes());
}
