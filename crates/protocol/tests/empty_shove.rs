//! Captured primary-slot collision checks and single-square shove misses.

mod coverage;

use protocol::{
    connected::{BareHandsId, OnlineId},
    reference::{Direction, Error, Value, decode, empty_shove},
};

/// Client collision check with zero candidates.
const CHECK: &[u8] = include_bytes!("fixtures/services/173-solo-shove.bin");
/// Client miss after relocating only the attack square.
const MISS: &[u8] = include_bytes!("fixtures/services/152-solo-shove.bin");

/// Reads a captured `body` against the player's assigned identities.
///
/// # Errors
///
/// Returns any invalid envelope, identity or strike error.
fn read(body: &[u8]) -> Result<Option<[f32; 3]>, Error> {
    empty_shove(body, OnlineId(0), BareHandsId(-2))
}

/// Verifies the different zero-count and one-zero-Hit layouts.
///
/// # Errors
///
/// Propagates decoding errors for either complete client fixture.
///
/// # Panics
///
/// Fails if a square, strike type or collision flag differs from the capture.
#[test]
fn solo_shove_reports() -> Result<(), Error> {
    use Value::{I16, I32, U8};
    assert!(matches!(
        decode(CHECK, Direction::Client)?.as_slice(),
        [I16(0), I32(-2), I32(0), I16(2)]
    ));
    assert_eq!(read(CHECK)?, None);
    coverage::record(CHECK);
    assert!(matches!(
        decode(MISS, Direction::Client)?.as_slice(),
        [I16(0), I32(-2), U8(1), I32(153), I16(0), U8(1), ..]
    ));
    assert_eq!(read(MISS)?, Some([101.0, 100.0, 0.0]));
    coverage::record(MISS);
    Ok(())
}

/// Rejects foreign identities, alternate attacks, invalid squares and framing.
///
/// # Panics
///
/// Fails if any mutation becomes a trusted primary-slot shove.
#[test]
fn restricted_shove_variants() {
    for body in [CHECK, MISS] {
        for end in 0..body.len() {
            assert!(read(&body[..end]).is_err());
        }
        assert!(read(&[body, &[0]].concat()).is_err());
        assert!(empty_shove(body, OnlineId(0), BareHandsId(-3)).is_err());
        let mut other = body.to_vec();
        other[4] = 1;
        assert!(read(&other).is_err());
    }
    assert!(empty_shove(MISS, OnlineId(4), BareHandsId(-2)).is_err());
    assert!(matches!(
        decode(CHECK, Direction::Server),
        Err(Error::Direction)
    ));
    for offset in [12, 14] {
        let mut collision = CHECK.to_vec();
        collision[offset] = 1;
        assert!(read(&collision).is_err());
    }
    for (offset, value) in [(13, 157), (26, 3), (39, 12), (40, 1), (58, 0), (77, 63)] {
        let mut strike = MISS.to_vec();
        strike[offset] = value;
        assert!(read(&strike).is_err(), "accepted change at {offset}");
    }
    for x in [1.5_f32, f32::NAN, f32::INFINITY] {
        let mut strike = MISS.to_vec();
        strike[82..86].copy_from_slice(&x.to_be_bytes());
        assert!(read(&strike).is_err());
    }
}
