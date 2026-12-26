//! Stock context-menu request for a building window on an unmodified client.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Error, ObjectActionKind, Packet, Source, smash_window},
    objects::{Object, Square},
};

/// Complete client envelope from the solo window recording, frame 77.
const REQUEST: &[u8] = include_bytes!("fixtures/equipment/window-smash.bin");

/// Checks the index-one storefront and the index-three office window from the road run.
///
/// # Errors
///
/// Propagates rejection of complete client requests.
///
/// # Panics
///
/// Fails if a reference, actor or host is lost or a trailing field is accepted.
#[test]
fn facade_requests_bind_real_window_indices() -> Result<(), Error> {
    let owner = OnlineId(0);
    for (body, reference, x, y, index) in [
        (
            include_bytes!("fixtures/equipment/shop-smash.bin").as_slice(),
            73,
            11687,
            8375,
            1,
        ),
        (
            include_bytes!("fixtures/equipment/office-smash.bin").as_slice(),
            76,
            11685,
            8389,
            3,
        ),
    ] {
        let (action, object) = smash_window(body, owner)?;
        assert_eq!(action, ActionId(reference));
        assert_eq!(
            object,
            Object {
                square: Square { x, y, z: 0 },
                index
            }
        );
        assert!(smash_window(body, OnlineId(1)).is_err());
        assert!(smash_window(&body[..body.len() - 1], owner).is_err());
        assert!(smash_window(&[body, &[0]].concat(), owner).is_err());
        coverage::record(body);
    }
    let body = include_bytes!("fixtures/equipment/shop-toggle.bin");
    let packet = Packet::decode(body, Source::Client)?;
    let attempt = packet.object_action(owner)?.unwrap();
    assert_eq!(attempt.action, ActionId(74));
    assert_eq!(attempt.kind, ObjectActionKind::Window);
    assert_eq!(attempt.square, [11687, 8375, 0]);
    assert_eq!(attempt.index, 1);
    assert!(packet.object_action(OnlineId(1)).is_err());
    coverage::record(body);
    Ok(())
}

/// Verifies the authenticated slot, reference and exact address at the west-facing pane.
///
/// # Errors
///
/// Propagates rejection of the verified message.
///
/// # Panics
///
/// Fails on a different action identity or object address.
#[test]
fn captured_building_window() -> Result<(), Error> {
    let (reference, pane) = smash_window(REQUEST, OnlineId(0))?;
    assert_eq!(reference, ActionId(4));
    assert_eq!(
        pane,
        Object {
            square: Square {
                x: 10774,
                y: 10270,
                z: 0
            },
            index: 2
        }
    );
    coverage::record(REQUEST);
    Ok(())
}

/// Rejects incomplete, ambiguous and mismatched requests before lookup.
///
/// # Panics
///
/// Fails if another player, extended message, corrupt object or vehicle action is accepted.
#[test]
fn window_requires_a_complete_owned_action() {
    let owner = OnlineId(0);
    for end in 0..REQUEST.len() {
        assert!(smash_window(&REQUEST[..end], owner).is_err());
    }
    assert!(smash_window(REQUEST, OnlineId(4)).is_err());
    let mut extra = REQUEST.to_vec();
    extra.push(0);
    assert!(smash_window(&extra, owner).is_err());
    for (offset, value) in [
        (3, 0),
        (6, 1),
        (9, b'X'),
        (27, 4),
        (43, 255),
        (54, 2),
        (55, 255),
        (57, 255),
        (65, 32),
        (80, 1),
    ] {
        let mut bad = REQUEST.to_vec();
        bad[offset] = value;
        assert!(smash_window(&bad, owner).is_err(), "offset {offset}");
    }
}
