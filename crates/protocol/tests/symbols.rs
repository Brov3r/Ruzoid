//! Source-derived examples for Build 42.23.0 public map textures.
//!
//! These test vectors are independent of captured traffic.

use protocol::symbols::{Icon, Operation, Request, SymbolId, withdrawal};

/// A symbol with default zoom bounds and a centered pivot, in wire order.
const ICON: &[u8] = &[
    0x41, 0x20, 0, 0, 0x41, 0x40, 0, 0, 0x3f, 0, 0, 0, 0x3f, 0, 0, 0, 0x3f, 0x80, 0, 0, 0, 0, 0, 0,
    255, 0, 0, 255, 1, 3, 0, 5, b'H', b'o', b'u', b's', b'e',
];

/// Checks both asymmetric metadata layouts and operation-specific lengths.
///
/// # Errors
///
/// Propagates an unexpected validation failure.
///
/// # Panics
///
/// Fails on an incorrect type, count, field order or accepted malformed input.
#[test]
fn public_texture_forms() -> Result<(), protocol::login::Error> {
    let add = [
        &[134, 0, 119, 3, 0, 0, 0, 0, 0, 0, 3, 65, 110, 110, 1, 1][..],
        ICON,
    ]
    .concat();
    let create = Request::decode(&add)?;
    assert_eq!(create.author, Some("Ann"));
    assert_eq!(create.operation, Operation::Add);
    let id = SymbolId(257);
    let expected = [
        &[134, 0, 119, 3, 0, 0, 0, 1, 1, 0, 3, 65, 110, 110, 1, 1][..],
        ICON,
    ]
    .concat();
    assert_eq!(create.icon.unwrap().publish(id, "Ann", false)?, expected);
    let update = [&[134, 0, 119, 5, 0, 0, 0, 1, 1][..], ICON].concat();
    let change = Request::decode(&update)?;
    assert_eq!(change.operation, Operation::Edit(id));
    assert_eq!(change.author, None);
    let expected = [
        &[
            134, 0, 119, 5, 0, 0, 0, 1, 1, 0, 0, 1, 1, 0, 3, 65, 110, 110, 1,
        ][..],
        ICON,
    ]
    .concat();
    assert_eq!(change.icon.unwrap().publish(id, "Ann", true)?, expected);
    let remove = [134, 0, 119, 4, 0, 0, 1, 1];
    let private = [134, 0, 119, 6, 0, 0, 1, 1];
    assert_eq!(Request::decode(&remove)?.operation, Operation::Remove(id));
    assert_eq!(Request::decode(&private)?.operation, Operation::Private(id));
    assert_eq!(withdrawal(id, false)?, remove);
    assert_eq!(withdrawal(id, true)?, private);
    for body in [&add[..], &update, &remove, &private] {
        for end in 0..body.len() {
            assert!(Request::decode(&body[..end]).is_err());
        }
        assert!(Request::decode(&[body, &[0]].concat()).is_err());
    }
    for (offset, byte) in [
        (3, 7),
        (4, 1),
        (8, 1),
        (14, 0),
        (14, 2),
        (14, 9),
        (15, 0),
        (44, 2),
        (45, 16),
    ] {
        let mut bad = add.clone();
        bad[offset] = byte;
        assert!(Request::decode(&bad).is_err());
    }
    Ok(())
}

/// Rejects invalid geometry and conditional zoom ranges before storage.
///
/// # Errors
///
/// Propagates failure to parse a bounded custom zoom.
///
/// # Panics
///
/// Fails on nonfinite fields, inverted limits or missing conditional bytes.
#[test]
fn zoom_and_coordinates() -> Result<(), protocol::login::Error> {
    let mut zoom = [
        &ICON[..29],
        &[15, 0x40, 0, 0, 0, 0x41, 0x80, 0, 0],
        &ICON[30..],
    ]
    .concat();
    assert_eq!(Icon::read(&zoom)?.name(), "House");
    for offset in [0, 4, 8, 12, 16, 20, 30, 34] {
        let mut bad = zoom.clone();
        bad[offset..offset + 4].copy_from_slice(&f32::NAN.to_be_bytes());
        assert!(Icon::read(&bad).is_err());
    }
    zoom[30..34].copy_from_slice(&17_f32.to_be_bytes());
    assert!(Icon::read(&zoom).is_err());
    assert!(withdrawal(SymbolId(0), false).is_err());
    assert!(
        Icon::read(ICON)?
            .publish(SymbolId(-1), "Ann", false)
            .is_err()
    );
    Ok(())
}
