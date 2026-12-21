//! Capture-based validation of the primary player's creation request.
mod coverage;

use protocol::create::CreatePlayer;

/// A670 after removal of transport headers and substitution of private fields.
const REQUEST: &[u8; 610] = include_bytes!("fixtures/create-player.bin");

/// Verifies field boundaries against the observed serializer positions.
///
/// # Panics
///
/// Fails on lost attributes, a wrong body section or altered wire order.
#[test]
fn captured_submission() {
    let player = CreatePlayer::decode(REQUEST).unwrap();
    assert_eq!(player.slot.0, 0);
    assert_eq!(player.region, "Muldraugh, KY");
    assert_eq!(player.profession, "base:unemployed");
    assert_eq!((player.forename, player.surname), ("Jane", "Exampleton"));
    assert!(player.female);
    assert_eq!(player.voice_type, 3);
    assert!(player.boosts.is_empty());
    assert_eq!(player.descriptor, &REQUEST[19..97]);
    assert_eq!(player.worn.len(), 5);
    assert_eq!(player.worn[0].location, "base:belt");
    assert_eq!(player.worn[1].kind, "Tshirt_PoloTINT");
    assert_eq!(player.worn[2].texture, "Item_SocksWhite");
    assert_eq!(player.worn[3].color, [0.25, 0.5, 0.75, 1.0]);
    assert_eq!(player.worn[4].texture_choice, -1);
    assert_eq!(player.visual, &REQUEST[519..608]);
    assert!(player.traits.is_empty());
    coverage::record(REQUEST);
}

/// Checks every truncated prefix as well as overlong and malformed requests.
///
/// # Panics
///
/// Fails if a broken boundary, invalid flag, number or count is accepted.
#[test]
fn rejects_broken_submissions() {
    for end in 0..REQUEST.len() {
        assert!(
            CreatePlayer::decode(&REQUEST[..end]).is_err(),
            "prefix {end}"
        );
    }
    let mut extended = REQUEST.to_vec();
    extended.push(0);
    assert!(CreatePlayer::decode(&extended).is_err());
    extended.resize(16 * 1024 + 1, 0);
    assert!(CreatePlayer::decode(&extended).is_err());
    for (offset, byte) in [
        (2, 4),
        (3, 1),
        (4, 255),
        (25, 255),
        (50, 2),
        (53, b'Z'),
        (71, 2),
        (72, 128),
        (89, 127),
        (96, 4),
        (98, 33),
        (519, 128),
        (541, 19),
        (598, 127),
        (601, 1),
        (608, 255),
    ] {
        let mut bad = *REQUEST;
        bad[offset] = byte;
        assert!(CreatePlayer::decode(&bad).is_err(), "offset {offset}");
    }
    for value in [f32::INFINITY, f32::NAN, -1.0, 1.001] {
        let mut bad = *REQUEST;
        bad[128..132].copy_from_slice(&value.to_be_bytes());
        assert!(CreatePlayer::decode(&bad).is_err());
    }
}

/// Verifies length-dependent lists against the Build 42 serializer layout.
///
/// # Panics
///
/// Fails on lost fields, trailing data or a duplicate trait.
#[test]
fn variable_traits_and_perks() {
    let mut body = REQUEST[..72].to_vec();
    body.extend(1i32.to_be_bytes());
    body.extend(b"\0\x07Fitness");
    body.extend(2i32.to_be_bytes());
    body.extend(&REQUEST[76..608]);
    body.extend(b"\0\x01\0\x11base:out of shape");
    let player = CreatePlayer::decode(&body).unwrap();
    assert_eq!(player.boosts, [("Fitness", 2)]);
    assert_eq!(player.traits, ["base:out of shape"]);
    assert_eq!(player.visual, &REQUEST[519..608]);
    let count = body.len() - 20;
    body[count] = 2;
    body.extend(b"\0\x11base:out of shape");
    assert!(CreatePlayer::decode(&body).is_err());
}
