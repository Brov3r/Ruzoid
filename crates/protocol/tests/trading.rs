//! Primary-player trade request and window closure from the services capture.

mod coverage;

use protocol::{connected::OnlineId, login::Error, social::Request};

/// Checks the captured primary slot and its distinct online destination.
///
/// # Panics
///
/// Fails if the reference reader rejects S2002 or swaps the player fields.
#[test]
fn captured_trade_request() {
    use protocol::reference::{Direction::Client, Value::I16, decode, encode};
    let body = include_bytes!("fixtures/social-trading-request.bin");
    let expected = [I16(0), I16(4)];
    assert!(decode(body, Client).is_ok_and(|fields| fields == expected));
    assert_eq!(encode(261, Client, &expected).unwrap(), body);
    coverage::record(body);
}

/// Checks the source-derived relay with an online sender outside local slots.
///
/// # Panics
///
/// Fails on swapped IDs, a client slot interpretation or invalid boundaries.
#[test]
fn derived_trade_relay() {
    use protocol::reference::{
        Direction::{Client, Server},
        Value::I16,
        decode, encode,
    };
    let body = [0x86, 1, 5, 0, 8, 0, 4];
    let expected = [I16(8), I16(4)];
    assert!(decode(&body, Server).is_ok_and(|fields| fields == expected));
    assert_eq!(encode(261, Server, &expected).unwrap(), body);
    assert!(decode(&body, Client).is_err());
    for end in 0..body.len() {
        assert!(decode(&body[..end], Server).is_err());
    }
    let mut extra = body.to_vec();
    extra.push(0);
    assert!(decode(&extra, Server).is_err());
}

/// Request and close address the same online peer in S2002 and S2118.
///
/// # Errors
///
/// Propagates an unexpected rejection of a complete client message.
///
/// # Panics
///
/// Fails on an incorrect operation or target, accepted truncation or trailing data.
#[test]
fn primary_trade_controls() -> Result<(), Error> {
    let destination = OnlineId(4);
    for (body, expected) in [
        (
            include_bytes!("fixtures/social-trading-request.bin").as_slice(),
            Request::Trade { destination },
        ),
        (
            include_bytes!("fixtures/social-trading-closed.bin").as_slice(),
            Request::CloseTrade { destination },
        ),
    ] {
        assert!(Request::decode(body, |_| None)? == expected);
        for end in 0..body.len() {
            assert!(Request::decode(&body[..end], |_| None).is_err());
        }
        let mut extra = body.to_vec();
        extra.push(0);
        assert!(Request::decode(&extra, |_| None).is_err());
        coverage::record(body);
    }
    Ok(())
}

/// The sender is a local slot and the destination is an independent online ID.
///
/// # Errors
///
/// Propagates rejection of a valid boundary destination.
///
/// # Panics
///
/// Fails on a non-primary sender, an unsupported state or an out-of-range peer.
#[test]
fn trade_fields_are_bounded() -> Result<(), Error> {
    let original = *include_bytes!("fixtures/social-trading-closed.bin");
    for (offset, value) in [(3, 1), (4, 1), (5, 255), (5, 4), (7, 1), (7, 255)] {
        let mut bad = original;
        bad[offset] = value;
        assert!(Request::decode(&bad, |_| None).is_err());
    }
    for id in [0_i16, 1023] {
        let mut control = original;
        control[5..7].copy_from_slice(&id.to_be_bytes());
        assert!(
            Request::decode(&control, |_| None)?
                == Request::CloseTrade {
                    destination: OnlineId(id),
                }
        );
    }
    Ok(())
}

/// Checks the captured closure and separately exercises the three source-derived ordinals.
///
/// # Panics
///
/// Fails on reordered IDs, unsupported state acceptance or incomplete parsing.
#[test]
fn agreement_states() {
    use protocol::reference::{
        Direction::Client,
        Value::{I16, U8},
        decode, encode,
    };
    let body = include_bytes!("fixtures/social-trading-closed.bin");
    let fields = [I16(0), I16(4), U8(0)];
    assert!(decode(body, Client).is_ok_and(|values| values == fields));
    assert_eq!(encode(266, Client, &fields).unwrap(), body);
    coverage::record(body);
    for state in 0..=4 {
        let mut packet = *body;
        packet[7] = state;
        assert_eq!(decode(&packet, Client).is_ok(), state <= 3);
    }
    for end in 0..body.len() {
        assert!(decode(&body[..end], Client).is_err());
    }
    assert!(decode(&[body.as_slice(), &[0]].concat(), Client).is_err());
}

/// Checks the server offer uses a size and one original record in place of a client item ID.
///
/// # Errors
///
/// Propagates an invalid catalog entry, instance or relay.
///
/// # Panics
///
/// Fails on an invalid recipient, length, record boundary or wire direction.
#[test]
fn saved_offer() -> Result<(), Error> {
    use protocol::{
        character::{Clothing, Definitions},
        equipment::ItemId,
        reference::{
            Direction::{Client, Server},
            decode,
        },
        social::trade_offer,
    };
    let mut defs = Definitions::default();
    defs.register_plain("Paperclip", 3407, 10)?;
    let item = Clothing::loot(ItemId(100), "Paperclip", &defs)?;
    let body = trade_offer(OnlineId(8), OnlineId(4), &item)?;
    assert_eq!(&body[..7], &[0x86, 1, 8, 0, 8, 0, 4]);
    assert_eq!(
        &body[7..11],
        &i32::try_from(item.record().len()).unwrap().to_be_bytes()
    );
    assert_eq!(&body[11..], item.record());
    assert!(decode(&body, Server).is_ok());
    assert!(decode(&body, Client).is_err());
    for end in 0..body.len() {
        assert!(decode(&body[..end], Server).is_err());
    }
    assert!(decode(&[body.as_slice(), &[0]].concat(), Server).is_err());
    for target in [-1, 8, 1024] {
        assert!(trade_offer(OnlineId(8), OnlineId(target), &item).is_err());
    }
    Ok(())
}
