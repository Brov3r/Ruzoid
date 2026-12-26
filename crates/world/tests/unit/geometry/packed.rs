//! Independent, small XZ fixture exercising the same reader as the full map.

use super::*;

/// A four-byte directory prefix compressed by liblzma with preset six and CRC64.
const SAMPLE: [u8; 60] = [
    253, 55, 122, 88, 90, 0, 0, 4, 230, 214, 180, 70, 2, 0, 33, 1, 22, 0, 0, 0, 116, 47, 229, 163,
    1, 0, 3, 82, 90, 84, 50, 0, 243, 229, 130, 105, 38, 76, 67, 131, 0, 1, 28, 4, 111, 44, 156,
    193, 31, 182, 243, 125, 1, 0, 0, 0, 0, 4, 89, 90,
];

/// A tiny output bound keeps malformed stream checks independent of the full map.
const PREFIX: Layout = Layout { size: 4, ..TERRAIN };

/// Requires exactly one full stream with the expected format and decoded length.
///
/// # Panics
///
/// Fails on an invalid stream being accepted or a changed directory prefix.
#[test]
fn exact_extent_and_format() {
    assert_eq!(&*PREFIX.decode(&SAMPLE).unwrap(), b"RZT2");
    for size in [3, 5] {
        assert!(Layout { size, ..PREFIX }.decode(&SAMPLE).is_err());
    }
    assert!(
        Layout {
            magic: STRUCTURES.magic,
            ..PREFIX
        }
        .decode(&SAMPLE)
        .is_err()
    );
    assert!(PREFIX.decode(&SAMPLE.repeat(2)).is_err());
    for end in [0, 7, 12, 27, 31, 32, 40, 48, 59] {
        assert!(PREFIX.decode(&SAMPLE[..end]).is_err());
    }
}

/// Rejects a valid stream requesting a 16 MiB dictionary before allocation.
///
/// # Panics
///
/// Fails if the memory limit is skipped or the stream has a different error.
#[test]
fn oversized_dictionary() {
    let mut large = SAMPLE;
    // The block properties and matching header CRC from liblzma preset seven.
    large[16..24].copy_from_slice(&[24, 0, 0, 0, 71, 88, 58, 67]);
    let error = PREFIX.decode(&large).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::OutOfMemory);
}

/// A full output buffer cannot conceal damaged data, a bad check or an invalid footer.
///
/// # Panics
///
/// Fails if a damaged byte escapes verification.
#[test]
fn validate_after_final_output_byte() {
    for index in [7, 30, 32, 43, 59] {
        let mut damaged = SAMPLE;
        damaged[index] ^= 1;
        assert!(
            PREFIX.decode(&damaged).is_err(),
            "accepted damaged byte {index}"
        );
    }
}
