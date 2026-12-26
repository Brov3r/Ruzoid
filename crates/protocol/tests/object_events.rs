//! Sanitized medical inspection and visual event fixtures from M and N.

mod coverage;

/// Checks the source-derived bulb-present branch for the red table lamp.
///
/// # Errors
///
/// Propagates valid ID 214 encoding errors.
///
/// # Panics
///
/// Fails on a missing bulb flag, wrong type, color conversion, battery
/// setting or unsupported map address. No synthetic bytes count as coverage.
#[test]
fn table_lamp_settings() -> Result<(), Error> {
    let mut lamp = Object {
        square: Square {
            x: 10772,
            y: 10274,
            z: 0,
        },
        index: 3,
    };
    let rgb = [181, 45, 70];
    let mut expected = vec![
        0x86, 0, 214, 1, 0, 3, 0, 0, 42, 20, 0, 0, 40, 34, 0, 1, 1, 0, 0, 1, 0, 14,
    ];
    expected.extend(b"Base.LightBulb");
    expected.extend([
        0, 0, 0, 0, 57, 131, 18, 111, 63, 53, 181, 182, 62, 52, 180, 181, 62, 140, 140, 141,
    ]);
    assert_eq!(lamp.table_lamp(rgb)?, expected);
    lamp.index = -1;
    assert!(lamp.table_lamp(rgb).is_err());
    lamp.index = 3;
    lamp.square.z = 32;
    assert!(lamp.table_lamp(rgb).is_err());
    lamp.square.z = 0;
    lamp.square.x = 65536;
    assert!(lamp.table_lamp(rgb).is_err());
    Ok(())
}

/// Submissions distinguish online claimants and zone bounds, and lights omit absent bulbs.
///
/// # Errors
///
/// Propagates rejection of complete sanitized frames.
///
/// # Panics
///
/// Fails on mismatched records or accepted partial or oversized submissions.
#[test]
fn zones_and_light() -> Result<(), Error> {
    let zone = protocol::objects::Zone {
        bounds: [10, 12, 20, 22],
        title: "zzzzzzz",
    };
    let claim = Request::Claim {
        player: OnlineId(4),
        title: "ccccccccccc",
        rectangle: [10, 12, 10, 10],
    };
    let a = include_bytes!("fixtures/objects-zone.bin").as_slice();
    let b = include_bytes!("fixtures/objects-claim.bin").as_slice();
    for (body, expected) in [(a, Request::Zone(zone)), (b, claim)] {
        assert!(Request::decode(body)? == expected);
        for i in 0..body.len() {
            assert!(Request::decode(&body[..i]).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(Request::decode(&extra).is_err());
        coverage::record(body);
    }
    verified(Response::Zone(zone).encode()?, a);
    let object = Object {
        square: Square { x: 10, y: 12, z: 0 },
        index: 3,
    };
    let lamp = Response::Lamp {
        object,
        flags: [true; 4],
        values: [0.5, 0.25, 1.0, 1.0, 1.0],
    };
    verified(lamp.encode()?, include_bytes!("fixtures/objects-lamp.bin"));
    Ok(())
}

use protocol::{
    connected::OnlineId,
    login::Error,
    objects::{
        Object, Request, Response, SpriteId, Square,
        inspection::{Part, Summary, update},
    },
};

/// Includes an event fixture by its literal filename stem.
macro_rules! sample {
    ($name:literal) => {
        include_bytes!(concat!("fixtures/objects-", $name, ".bin")).as_slice()
    };
}

/// Checks `actual` against the complete `body` and records its game ID.
///
/// # Panics
///
/// Fails on any difference from the sanitized frame.
fn verified(actual: Vec<u8>, body: &[u8]) {
    assert_eq!(actual, body);
    coverage::record(body);
}

/// Only the primary slot can request or stop an observed inspection.
///
/// # Errors
///
/// Propagates rejection of the complete control frames.
///
/// # Panics
///
/// Fails on incorrect identities, variants or accepted malformed controls.
#[test]
fn inspection_controls() -> Result<(), Error> {
    for (body, start) in [
        (sample!("inspect-start"), true),
        (sample!("inspect-stop"), false),
    ] {
        assert!(
            Request::decode(body)?
                == Request::Inspect {
                    start,
                    subject: OnlineId(4)
                }
        );
        for n in 0..body.len() {
            assert!(Request::decode(&body[..n]).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(Request::decode(&extra).is_err());
        coverage::record(body);
    }
    for (offset, value) in [(3, 2), (5, 1), (6, 4)] {
        let mut bad = sample!("inspect-start").to_vec();
        bad[offset] = value;
        assert!(Request::decode(&bad).is_err());
    }
    Ok(())
}

/// Each of the seven observed damage layouts preserves the nested terminators.
///
/// # Errors
///
/// Propagates unexpected rejection of a summary or part sequence.
///
/// # Panics
///
/// Fails on mismatched tags, omitted fields or acceptance of duplicate parts.
#[test]
fn inspection_reports() -> Result<(), Error> {
    let a = OnlineId(0);
    let b = OnlineId(4);
    let summary = Some(Summary {
        health: 100.0,
        pain: 0,
        fake_infection: false,
        infection: 0.0,
    });
    let health = Part {
        health: Some(50.0),
        ..Part::default()
    };
    let wound = Part {
        infection: Some(1.0),
        infected: Some(true),
        ..Part::default()
    };
    let bandage = Part {
        bandaged: Some(true),
        scratched: Some(true),
        bandage_life: Some(1.0),
        bandage: Some("xxxxxxxxxxxx"),
        bandage_xp: Some(true),
        ..Part::default()
    };
    verified(update(a, b, summary, &[])?, sample!("inspect-summary"));
    verified(
        update(a, b, summary, &[health])?,
        sample!("inspect-summary-part"),
    );
    verified(update(a, b, None, &[health])?, sample!("inspect-part"));
    verified(update(a, b, None, &[wound])?, sample!("inspect-wound"));
    verified(update(a, b, None, &[bandage])?, sample!("inspect-bandage"));
    for (infected, body) in [
        (false, sample!("inspect-full")),
        (true, sample!("inspect-infection")),
    ] {
        let mut parts = vec![Part {
            health: health.health,
            scratched: Some(true),
            scratch_time: Some(1.0),
            splint: Some(""),
            ..if infected { wound } else { Part::default() }
        }];
        parts.extend((1..17).map(|index| Part {
            index,
            splint: Some(""),
            bandage: (!infected).then_some(""),
            ..Part::default()
        }));
        verified(update(a, b, summary, &parts)?, body);
    }
    assert!(update(a, a, summary, &[]).is_err());
    assert!(update(a, b, None, &[]).is_err());
    assert!(update(a, b, None, &[health, health]).is_err());
    assert!(
        update(
            a,
            b,
            None,
            &[Part {
                index: 17,
                ..health
            }]
        )
        .is_err()
    );
    assert!(
        update(
            a,
            b,
            None,
            &[Part {
                health: Some(f32::NAN),
                ..health
            }]
        )
        .is_err()
    );
    Ok(())
}

/// Visual events distinguish float positions from narrow and wide object references.
///
/// # Errors
///
/// Propagates unexpected encoding failures.
///
/// # Panics
///
/// Fails on differing event payloads, invalid IDs or nonfinite positions.
#[test]
fn feedback_and_effects() -> Result<(), Error> {
    let halo = Response::Halo {
        player: OnlineId(4),
        text: &"h".repeat(63),
        separator: "sssss",
    };
    verified(halo.encode()?, sample!("halo"));
    let object = Object {
        square: Square { x: 10, y: 12, z: 0 },
        index: 3,
    };
    let position = [10.25, 12.5, 0.0];
    let stain = Response::Stain {
        position,
        kind: 1,
        square: [10.0, 12.0, 0.0],
    };
    verified(stain.encode()?, sample!("stain"));
    let impact = Response::Splatter {
        position,
        direction: [1.0, 0.0],
    };
    verified(impact.encode()?, sample!("splatter"));
    let sprite = Response::Sprite {
        object,
        sprite: SpriteId(1),
    };
    verified(sprite.encode()?, sample!("sprite"));
    let overlay = Response::Overlay {
        object,
        name: "oooooooooooooooo",
    };
    verified(overlay.encode()?, sample!("overlay"));
    assert!(
        Response::Stain {
            position: [f32::NAN; 3],
            kind: 1,
            square: position
        }
        .encode()
        .is_err()
    );
    assert!(
        Response::Halo {
            player: OnlineId(-1),
            text: "OK",
            separator: ""
        }
        .encode()
        .is_err()
    );
    Ok(())
}
