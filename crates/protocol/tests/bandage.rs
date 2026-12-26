//! Self-treatment action from the live unmodified 42.23.0 client.

mod coverage;
use protocol::{
    connected::OnlineId,
    equipment::{ActionId, ApplyBandage, Dressing, Error, ItemId},
};

/// Solo treatment recording, frame 16, right forearm.
const BODY: &[u8] = include_bytes!("fixtures/equipment/apply-bandage.bin");

/// Solo removal frame 12 after reloading the same right forearm.
const REMOVE: &[u8] = include_bytes!("fixtures/equipment/remove-bandage.bin");

/// Validates the explicit absent item, ownership, size and direction of the operation.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete stock request.
///
/// # Panics
///
/// Fails if removal can smuggle an input or address a different patient.
#[test]
fn self_removal() -> Result<(), Error> {
    let decode = |body: &[u8]| Dressing::decode(body, OnlineId(0));
    assert_eq!(
        decode(REMOVE)?,
        Dressing::Remove {
            action: ActionId(1),
            part: 3
        }
    );
    coverage::record(REMOVE);
    assert!(ApplyBandage::decode(REMOVE, OnlineId(0)).is_err());
    assert!(Dressing::decode(REMOVE, OnlineId(4)).is_err());
    for end in 0..REMOVE.len() {
        assert!(decode(&REMOVE[..end]).is_err());
    }
    for (offset, value) in [(70, 6), (84, 4), (85, 1), (89, 17), (98, 1)] {
        let mut bad = REMOVE.to_vec();
        bad[offset] = value;
        assert!(decode(&bad).is_err());
    }
    assert!(decode(&[REMOVE, &[0]].concat()).is_err());
    assert!(decode(&[REMOVE, &[0; 16384]].concat()).is_err());
    Ok(())
}

/// Verifies all three references and the positive root item ID.
///
/// # Errors
///
/// Propagates an unexpected rejection of the stock envelope.
///
/// # Panics
///
/// Fails if the action, anatomical index or item identity changes.
#[test]
fn self_treatment() -> Result<(), Error> {
    assert_eq!(
        ApplyBandage::decode(BODY, OnlineId(0))?,
        ApplyBandage {
            action: ActionId(3),
            item: ItemId(0x4afd_ded2),
            part: 3,
        }
    );
    coverage::record(BODY);
    Ok(())
}

/// Rejects foreign authority, substitution and damaged or oversized tables.
///
/// # Panics
///
/// Fails if a malformed self-treatment request can be authorized.
#[test]
fn reject_forged_treatment() {
    let rejects = |body: &[u8]| ApplyBandage::decode(body, OnlineId(0)).is_err();
    assert!(ApplyBandage::decode(BODY, OnlineId(4)).is_err());
    for end in 0..BODY.len() {
        assert!(rejects(&BODY[..end]));
    }
    assert!(rejects(&[BODY, &[0]].concat()));
    assert!(rejects(&[BODY, &[0; 16384]].concat()));
    for (offset, byte) in [
        (3, 0),
        (6, 4),
        (9, b'X'),
        (28, 6),
        (43, 4),
        (44, 255),
        (61, 4),
        (62, 255),
        (71, 9),
        (73, 4),
        (74, 255),
        (91, 4),
        (92, 255),
        (96, 17),
        (105, 0),
    ] {
        let mut bad = BODY.to_vec();
        bad[offset] = byte;
        assert!(rejects(&bad), "offset {offset}");
    }
}
