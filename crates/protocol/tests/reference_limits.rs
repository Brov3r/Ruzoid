//! Failure boundaries shared by the source-derived Build 42.23.0 codecs.

use protocol::reference::{
    Direction::{Client, Server},
    Error, Value, decode, encode,
};

/// Verifies string length in UTF-8 bytes including the signed length boundary.
///
/// # Panics
///
/// Fails on an accepted negative length, malformed sequence or string truncation.
#[test]
fn string_lengths() {
    let text = "a".repeat(32_765) + "\u{00e9}";
    let packet = encode(98, Client, &[Value::Utf(&text)]).unwrap();
    assert_eq!(&packet[..5], &[0x86, 0, 98, 127, 255]);
    assert!(matches!(decode(&packet,Client).unwrap().as_slice(),[Value::Utf(s)] if *s==text));
    assert_eq!(
        encode(98, Client, &[Value::Utf(&(text + "a"))]),
        Err(Error::Length)
    );
    assert!(matches!(
        decode(&[0x86, 0, 98, 0, 1, 0xff], Client),
        Err(Error::Field)
    ));
    let mut invalid = vec![0x86, 0, 98, 128, 0];
    invalid.resize(32_773, 65);
    assert!(matches!(decode(&invalid, Client), Err(Error::Length)));
}

/// Exercises the message and expanded field budgets independently of list sizes.
///
/// # Panics
///
/// Fails if a large record is accepted or a partial list escapes on error.
#[test]
fn expansion_limits() {
    let mut huge = vec![0x86, 0, 190];
    huge.resize((1 << 20) + 1, 0);
    assert!(matches!(decode(&huge, Server), Err(Error::Length)));
    assert_eq!(
        encode(190, Server, &vec![Value::U8(0); 65537]),
        Err(Error::Length)
    );

    // ID 163 has five fields per thump including its target coordinates.
    let mut thumps = vec![0x86, 0, 163];
    thumps.extend(14_000_i16.to_be_bytes());
    thumps.resize(5 + 14_000 * 18, 0);
    assert!(matches!(decode(&thumps, Client), Err(Error::Length)));
}

/// Confirms that unknown IDs, captured-only IDs and wrong senders stay separate.
///
/// # Panics
///
/// Fails if an invalid envelope falls through to a permissive parser.
#[test]
fn dispatch_boundaries() {
    for id in [1u16, 7, 120, 122, 153, 158, 306, u16::MAX] {
        let [a, b] = id.to_be_bytes();
        for sender in [Client, Server] {
            assert!(matches!(
                decode(&[0x86, a, b], sender),
                Err(Error::Unsupported)
            ));
        }
    }
    assert!(matches!(decode(&[0x85, 0, 190], Server), Err(Error::Field)));
    assert!(matches!(
        decode(&[0x86, 0, 190], Client),
        Err(Error::Direction)
    ));
    assert!(matches!(
        decode(&[0x86, 0, 175, 0, 0], Server),
        Err(Error::Direction)
    ));
}
