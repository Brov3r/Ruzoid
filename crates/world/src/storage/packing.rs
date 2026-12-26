//! Delta stream shared by Cargo's index builder and the startup decoder.

/// One byte identifies a complete common row, including its coordinate delta.
pub(crate) const ROW_CODES: u8 = 128;
/// The next codes select a common coordinate delta followed by a suffix code.
pub(crate) const STEP_CODES: u8 = 127;
/// The last code introduces a literal delta or a literal suffix in its own table.
pub(crate) const LITERAL: u8 = 255;

/// Reads a big-endian five-byte tile `key` as an unsigned integer.
pub(crate) fn coordinate([a, b, c, d, z]: [u8; 5]) -> u64 {
    u64::from_be_bytes([0, 0, 0, a, b, c, d, z])
}

/// Consumes the first `size` bytes of `input`, returning nothing on truncation.
fn take<'a>(input: &mut &'a [u8], size: usize) -> Option<&'a [u8]> {
    let (value, rest) = input.split_at_checked(size)?;
    *input = rest;
    Some(value)
}

/// Reads one unsigned base-128 coordinate delta from `input` in at most six bytes.
///
/// Returns nothing on truncation or continuation past the last group.
fn literal(input: &mut &[u8]) -> Option<u64> {
    let mut step = 0;
    for shift in (0..40).step_by(7) {
        let (&part, rest) = input.split_first()?;
        *input = rest;
        step |= u64::from(part & 127) << shift;
        if part < 128 {
            return Some(step);
        }
    }
    None
}

/// Restores exactly `count` sorted records of width `N` from `input`.
///
/// Returns nothing for unknown widths, incomplete tables, a truncated row,
/// a coordinate outside 40 bits or trailing bytes. Cargo compares every
/// output byte with the original input before embedding a stream.
pub(crate) fn unpack<const N: usize>(mut input: &[u8], count: usize) -> Option<Box<[[u8; N]]>> {
    if !matches!(N, 6 | 7 | 9) {
        return None;
    }
    let width = N - 5;
    let rows = take(&mut input, usize::from(ROW_CODES) * N)?
        .as_chunks::<N>()
        .0;
    let steps = take(&mut input, usize::from(STEP_CODES) * 5)?
        .as_chunks::<5>()
        .0;
    let tails = take(&mut input, usize::from(LITERAL) * width)?;
    if count == 0 || count > input.len() {
        return None;
    }
    let mut records = Vec::with_capacity(count);
    let mut key = 0_u64;
    for _ in 0..count {
        let (&code, rest) = input.split_first()?;
        input = rest;
        let (delta, tail) = if code < ROW_CODES {
            let (step, tail) = rows.get(usize::from(code))?.split_first_chunk::<5>()?;
            (coordinate(*step), tail)
        } else {
            let delta = if code == LITERAL {
                literal(&mut input)?
            } else {
                coordinate(*steps.get(usize::from(code - ROW_CODES))?)
            };
            let (&suffix, rest) = input.split_first()?;
            input = rest;
            let tail = if suffix == LITERAL {
                take(&mut input, width)?
            } else {
                let offset = usize::from(suffix) * width;
                tails.get(offset..offset + width)?
            };
            (delta, tail)
        };
        key = key.checked_add(delta)?;
        if key >= 1 << 40 {
            return None;
        }
        let mut row = [0; N];
        let (head, attributes) = row.split_at_mut_checked(5)?;
        head.copy_from_slice(&key.to_be_bytes()[3..]);
        attributes.copy_from_slice(tail);
        records.push(row);
    }
    input.is_empty().then(|| records.into_boxed_slice())
}
