//! Household pane reports, curtain state and correlated timed action replies.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Packet},
    objects::{Object, Square, WindowReport, curtain_state},
};

/// Borrows the complete household fixture identified by its literal stem.
macro_rules! sample {
    ($name:literal) => {
        include_bytes!(concat!("fixtures/terrain-observed/", $name, ".bin")).as_slice()
    };
}

/// Verified west pane in the household reference run.
const PANE: Object = Object {
    square: Square {
        x: 10720,
        y: 10630,
        z: 0,
    },
    index: 3,
};

/// Compares both reports against the shared writer and every prefix against the decoder.
///
/// # Errors
///
/// Propagates valid report decoding or authoritative encoding errors.
///
/// # Panics
///
/// Fails on a wrong address, substituted flag, damage or malformed acceptance.
#[test]
fn intact_pane_reports() -> Result<(), protocol::login::Error> {
    for (body, open) in [
        (sample!("pane-open"), true),
        (sample!("pane-closed"), false),
    ] {
        let expected = WindowReport { object: PANE, open };
        assert_eq!(WindowReport::decode(body)?, expected);
        assert_eq!(expected.encode()?, body);
        for n in 0..body.len() {
            assert!(WindowReport::decode(&body[..n]).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(WindowReport::decode(&extra).is_err());
        coverage::record(body);
    }
    for (offset, byte) in [
        (2, 196),
        (3, 255),
        (14, 1),
        (15, 4),
        (16, 0),
        (17, 1),
        (18, 8),
        (19, 2),
        (20, 1),
        (21, 1),
        (22, 1),
        (23, 1),
        (27, 49),
    ] {
        let mut invalid = sample!("pane-open").to_vec();
        invalid[offset] = byte;
        assert!(WindowReport::decode(&invalid).is_err(), "{offset}");
    }
    let curtain = Object { index: 4, ..PANE };
    assert_eq!(curtain_state(curtain, false)?, sample!("curtain-closed"));
    coverage::record(sample!("curtain-closed"));
    assert!(
        WindowReport {
            object: curtain,
            open: true
        }
        .encode()
        .is_err()
    );
    assert!(curtain_state(Object { index: 2, ..PANE }, true).is_err());
    Ok(())
}

/// Checks class 26 and 8 floor widths against the ground fixtures.
///
/// # Panics
///
/// Fails on truncation of signed floors, acceptance of invalid addresses
/// or a change to any unrelated header or body byte.
#[test]
fn multilevel_window_reports_preserve_signed_floors() {
    use protocol::objects::floor_curtain_state;
    let raw = sample!("pane-open");
    let original = WindowReport::decode_world(raw).unwrap();
    assert_eq!(original.encode_world().unwrap(), raw);
    for z in [-32_i8, -17, -1, 0, 1, 27, 31] {
        let mut pane = original;
        pane.object.square.z = z;
        pane.object.index = 1;
        let mut expected = raw.to_vec();
        expected[11..15].copy_from_slice(&i32::from(z).to_be_bytes());
        expected[15] = 1;
        assert_eq!(pane.encode_world().unwrap(), expected);
        assert_eq!(WindowReport::decode_world(&expected).unwrap(), pane);
        let curtain = Object {
            index: 2,
            square: pane.object.square,
        };
        let mut closed = sample!("curtain-closed").to_vec();
        closed[11..15].copy_from_slice(&i32::from(z).to_be_bytes());
        closed[15] = 2;
        assert_eq!(floor_curtain_state(curtain, false).unwrap(), closed);
    }
    for end in 0..raw.len() {
        assert!(WindowReport::decode_world(&raw[..end]).is_err());
    }
    assert!(WindowReport::decode_world(&[raw, &[0]].concat()).is_err());
    for z in [-33_i32, 32, 257, i32::MIN, i32::MAX] {
        let mut bad = raw.to_vec();
        bad[11..15].copy_from_slice(&z.to_be_bytes());
        assert!(WindowReport::decode_world(&bad).is_err());
    }
    for index in [127_u8, 128, 255] {
        let mut bad = raw.to_vec();
        bad[15] = index;
        assert!(WindowReport::decode_world(&bad).is_err());
    }
}

/// Confirms both timed durations and the independent Done replies.
///
/// # Errors
///
/// Propagates an encoding error for the verified replies.
///
/// # Panics
///
/// Fails on any duration, reference, player or marker difference.
#[test]
fn opening_replies() -> Result<(), protocol::equipment::Error> {
    for (reference, duration, body) in [
        (132, Some(20), sample!("pane-accept")),
        (132, None, sample!("pane-done")),
        (140, Some(0), sample!("curtain-accept")),
        (140, None, sample!("curtain-done")),
    ] {
        let reply = Packet::TimedResult {
            action: ActionId(reference),
            player: OnlineId(4),
            duration,
        };
        assert_eq!(reply.encode()?, body);
        coverage::record(body);
    }
    Ok(())
}
