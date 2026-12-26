//! Directional tests of cooperative slot, safety, consent and zombie references.

mod coverage;

use protocol::{
    connected::OnlineId,
    cooperative::{Error, Medical, Packet, ZombieId},
};

/// Whether the sender is a client, expected game ID and sanitized reference message.
const CASES: &[(bool, u8, &[u8])] = &[
    (true, 8, include_bytes!("fixtures/cooperative/connect.bin")),
    (true, 8, include_bytes!("fixtures/cooperative/ready.bin")),
    (false, 9, include_bytes!("fixtures/cooperative/granted.bin")),
    (true, 23, include_bytes!("fixtures/cooperative/safety.bin")),
    (
        false,
        23,
        include_bytes!("fixtures/cooperative/safety-remote.bin"),
    ),
    (true, 23, include_bytes!("fixtures/cooperative/toggle.bin")),
    (
        false,
        23,
        include_bytes!("fixtures/cooperative/toggle-remote.bin"),
    ),
    (
        true,
        35,
        include_bytes!("fixtures/cooperative/medical-request.bin"),
    ),
    (
        false,
        35,
        include_bytes!("fixtures/cooperative/medical-request-remote.bin"),
    ),
    (
        true,
        36,
        include_bytes!("fixtures/cooperative/medical-accept.bin"),
    ),
    (
        false,
        36,
        include_bytes!("fixtures/cooperative/medical-accept-remote.bin"),
    ),
    (
        false,
        45,
        include_bytes!("fixtures/cooperative/assignment.bin"),
    ),
    (
        false,
        45,
        include_bytes!("fixtures/cooperative/repeated.bin"),
    ),
    (false, 45, include_bytes!("fixtures/cooperative/empty.bin")),
    (true, 51, include_bytes!("fixtures/cooperative/missing.bin")),
    (
        false,
        55,
        include_bytes!("fixtures/cooperative/control.bin"),
    ),
    (true, 57, include_bytes!("fixtures/cooperative/fall.bin")),
    (
        true,
        57,
        include_bytes!("fixtures/cooperative/fall-nearby.bin"),
    ),
];

/// Reads `body` with the sender direction selected by `client`.
///
/// # Errors
///
/// Propagates rejection of an unsupported envelope or a malformed field.
fn decode(client: bool, body: &[u8]) -> Result<Packet<'_>, Error> {
    if client {
        Packet::decode_client(body)
    } else {
        Packet::decode_server(body)
    }
}

/// Checks every captured direction, all truncated forms and trailing bytes.
///
/// # Errors
///
/// Propagates unexpected decoding and encoding failures.
///
/// # Panics
///
/// Fails for a wrong message variant or any framing or serialization mismatch.
#[test]
fn reference_envelopes() -> Result<(), Error> {
    for &(client, id, body) in CASES {
        let packet = decode(client, body)?;
        let expected = match packet {
            Packet::Connect { .. } | Packet::Ready { .. } => 8,
            Packet::Granted => 9,
            Packet::Safety { .. } => 23,
            Packet::MedicalRequest { kind, .. } | Packet::MedicalDelivery { kind, .. } => {
                match kind {
                    Medical::Request => 35,
                    Medical::Accept => 36,
                }
            }
            Packet::Assigned(_) => 45,
            Packet::Missing(_) => 51,
            Packet::Control { .. } => 55,
            Packet::Fall { .. } => 57,
        };
        assert_eq!(id, expected);
        assert_eq!(packet.encode()?, body);
        coverage::record(body);
        for end in 0..body.len() {
            assert!(
                decode(client, &body[..end]).is_err(),
                "ID {id}, prefix {end}"
            );
        }
        assert!(decode(client, &[body, &[0]].concat()).is_err());
    }
    Ok(())
}

/// Verifies that resolving slot zero changes only the medical sender reference.
///
/// # Errors
///
/// Propagates unexpected rejection of the observed request or acceptance.
///
/// # Panics
///
/// Fails for a reversed target, spoofed sender or acceptance of a self-delivery.
#[test]
fn medical_sender_resolution() -> Result<(), Error> {
    for (incoming, reply, expected, sender, target) in [
        (
            include_bytes!("fixtures/cooperative/medical-request.bin"),
            include_bytes!("fixtures/cooperative/medical-request-remote.bin"),
            Medical::Request,
            4,
            8,
        ),
        (
            include_bytes!("fixtures/cooperative/medical-accept.bin"),
            include_bytes!("fixtures/cooperative/medical-accept-remote.bin"),
            Medical::Accept,
            8,
            0,
        ),
    ] {
        let (kind, dst) = Medical::decode(incoming)?;
        assert_eq!((kind, dst), (expected, OnlineId(target)));
        assert_eq!(&kind.encode(OnlineId(sender), dst)?, reply);
        assert!(Medical::decode(reply).is_err());
        assert!(kind.encode(dst, dst).is_err());
        assert!(kind.encode(OnlineId(-1), dst).is_err());
    }
    assert!(Medical::decode(&[0x86, 0, 35, 0, 0, 4, 0]).is_err());
    Ok(())
}

/// Checks account, grid and assignment fields independently of the encoder.
///
/// # Errors
///
/// Propagates failed decoding of the sanitized recovery or authority list.
///
/// # Panics
///
/// Fails if a name or coordinate changes, or an observed duplicate is discarded.
#[test]
fn recovery_and_authority() -> Result<(), Error> {
    assert!(matches!(
        Packet::decode_client(include_bytes!("fixtures/cooperative/connect.bin"))?,
        Packet::Connect {
            username: "Tester",
            position: [1200.5, 3400.5]
        }
    ));
    let Packet::Assigned(ids) =
        Packet::decode_server(include_bytes!("fixtures/cooperative/repeated.bin"))?
    else {
        panic!()
    };
    assert_eq!(ids.len(), 105);
    assert!(ids.iter().enumerate().any(|(i, id)| ids[..i].contains(id)));
    assert_eq!(
        Packet::Granted.encode()?.as_slice(),
        include_bytes!("fixtures/cooperative/granted.bin")
    );
    Ok(())
}

/// Restricts primary slots, safety fields, actor references and entity counts.
///
/// # Panics
///
/// Fails if an invalid case is accepted or causes the decoder to panic.
#[test]
fn malformed_messages() {
    for (client, body, offset, value) in [
        (
            true,
            include_bytes!("fixtures/cooperative/connect.bin").as_slice(),
            5,
            255,
        ),
        (
            true,
            include_bytes!("fixtures/cooperative/ready.bin").as_slice(),
            5,
            1,
        ),
        (
            false,
            include_bytes!("fixtures/cooperative/granted.bin").as_slice(),
            3,
            0,
        ),
        (
            true,
            include_bytes!("fixtures/cooperative/safety.bin").as_slice(),
            5,
            2,
        ),
        (
            false,
            include_bytes!("fixtures/cooperative/assignment.bin").as_slice(),
            3,
            255,
        ),
        (
            true,
            include_bytes!("fixtures/cooperative/missing.bin").as_slice(),
            5,
            255,
        ),
        (
            false,
            include_bytes!("fixtures/cooperative/control.bin").as_slice(),
            5,
            4,
        ),
        (
            true,
            include_bytes!("fixtures/cooperative/fall.bin").as_slice(),
            5,
            2,
        ),
    ] {
        let mut bad = body.to_vec();
        bad[offset] = value;
        assert!(decode(client, &bad).is_err());
    }
    let mut bad = *include_bytes!("fixtures/cooperative/safety.bin");
    bad[7..11].copy_from_slice(&f32::NAN.to_be_bytes());
    assert!(Packet::decode_client(&bad).is_err());
    assert!(Packet::decode_client(&[0x86, 0, 51, 0, 0]).is_err());
    assert!(Packet::Assigned(vec![ZombieId(4); 1025]).encode().is_err());
    assert!(Packet::Ready { width: 21 }.encode().is_err());
    assert!(Packet::decode_server(include_bytes!("fixtures/cooperative/missing.bin")).is_err());
}

/// Verifies both stock request stages and the conditional refusal fields.
///
/// # Errors
///
/// Propagates valid request or reply construction failures.
///
/// # Panics
///
/// Fails on slot confusion, missing reason, malformed input or accidental access.
#[test]
fn occupied_slots() -> Result<(), Error> {
    use protocol::cooperative::occupied_reply;
    for body in [
        include_bytes!("fixtures/cooperative/connect.bin").as_slice(),
        include_bytes!("fixtures/cooperative/ready.bin").as_slice(),
    ] {
        let denial = occupied_reply(body)?;
        assert_eq!(&denial[..5], &[0x86, 0, 9, 0, 0]);
        assert_eq!(
            usize::from(u16::from_be_bytes([denial[5], denial[6]])),
            denial.len() - 7
        );
        assert_eq!(&denial[7..], b"Primary character already connected.");
        coverage::record(body);
        for end in 0..body.len() {
            assert!(occupied_reply(&body[..end]).is_err());
        }
        assert!(occupied_reply(&[body, &[0]].concat()).is_err());
    }
    for slot in 1..=3 {
        let request = [0x86, 0, 8, 2, slot, slot, 13];
        assert_eq!(&occupied_reply(&request)?[..5], &[0x86, 0, 9, 0, slot]);
        assert!(Packet::decode_client(&request).is_err());
    }
    assert!(occupied_reply(&[0x86, 0, 8, 2, 1, 2, 13]).is_err());
    assert!(occupied_reply(&[0x86, 0, 8, 2, 4, 4, 13]).is_err());
    Ok(())
}
