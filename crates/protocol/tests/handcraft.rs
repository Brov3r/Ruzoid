//! Captured and source-derived checks for ID 122 handcrafting.

mod coverage;

#[path = "handcraft/request.rs"]
mod request;

use protocol::{
    connected::OnlineId,
    equipment::{ActionId, Error, Handcraft, ItemId, Packet, Source},
};
use request::request;

/// Verifies the eight search hints and matching cotton input from solo frame 103.
///
/// # Errors
///
/// Propagates an incompatible request, table or encoding.
///
/// # Panics
///
/// Fails on an incorrect actor, ingredient, trailing field or undefined hint.
#[test]
fn captured_cotton_request() -> Result<(), Error> {
    let body = include_bytes!("fixtures/equipment/rip-cotton.bin");
    let parsed = Handcraft::decode(body, OnlineId(4))?;
    assert_eq!(parsed.action, ActionId(16));
    assert_eq!(parsed.recipe, "Base.RipClothing");
    assert_eq!(parsed.item, ItemId(701));
    assert_eq!(body[194], 0);
    let packet = Packet::decode(body, Source::Client)?;
    assert_eq!(packet.encode()?, body);
    coverage::record(body);
    for offset in [194, 272, 293] {
        let mut bad = *body;
        bad[offset] = 127;
        assert!(Handcraft::decode(&bad, OnlineId(4)).is_err());
    }
    Ok(())
}

/// Checks exact primary ownership references and the generic action framing.
///
/// # Errors
///
/// Propagates an incompatible request, table or encoding.
///
/// # Panics
///
/// Fails if the parser misidentifies a request or accepts a different actor.
#[test]
fn single_manual_input() -> Result<(), Error> {
    let body = request(10, "Base.CraftSheetRope", 701);
    let parsed = Handcraft::decode(&body, OnlineId(4))?;
    assert_eq!(parsed.action, ActionId(10));
    assert_eq!(parsed.item, ItemId(701));
    assert_eq!(parsed.recipe, "Base.CraftSheetRope");
    assert!(Handcraft::decode(&body, OnlineId(0)).is_err());
    let packet = Packet::decode(&body, Source::Client)?;
    assert!(matches!(
        packet,
        Packet::TimedRequest {
            kind: "ISHandcraftAction",
            ..
        }
    ));
    assert_eq!(packet.encode()?, body);
    assert!(Packet::decode(&body, Source::Server).is_err());
    Ok(())
}

/// Rejects hostile counts, duplicate input disagreement, truncation and extra bytes.
///
/// # Panics
///
/// Fails if a field vanishes from the test message or invalid data passes.
#[test]
fn hostile_craft_arguments() {
    let body = request(10, "Base.CraftSheetRope", 701);
    let reject = |bytes: &[u8]| {
        assert!(Handcraft::decode(bytes, OnlineId(4)).is_err());
        assert!(Packet::decode(bytes, Source::Client).is_err());
    };
    for end in 0..body.len() {
        reject(&body[..end]);
    }
    reject(&[body.as_slice(), &[0]].concat());
    reject(&[body.as_slice(), &[0; 16384]].concat());
    reject(&request(0, "Base.UntieSheetRope", 701));
    reject(&request(1, "Base.UntieSheetRope", -1));
    reject(&request(1, "Unknown.Script", 701));
    for (name, offset) in [
        ("containers", 1),
        ("containers", 4),
        ("containers", 5),
        ("manualInputs", 4),
        ("manualInputs", 5),
        ("manualInputs", 13),
        ("items", 4),
        ("items", 8),
        ("items", 12),
        ("craftBench", 0),
        ("recipeItem", 0),
        ("variableInputRatio", 1),
        ("eatPercentage", 8),
    ] {
        let mut bad = body.clone();
        let start = bad
            .windows(name.len())
            .position(|v| v == name.as_bytes())
            .unwrap();
        bad[start + name.len() + offset] ^= 0x80;
        reject(&bad);
    }
}
