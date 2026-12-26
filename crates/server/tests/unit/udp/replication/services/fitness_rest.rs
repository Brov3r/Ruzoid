//! Private refusals for structurally valid but unsupported timed actions.

use super::*;
use protocol::equipment::{Packet, Source};

/// Stock exercise request with sanitized display strings.
const BURPEES: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/equipment/fitness-burpees.bin");
/// Second exercise shape with a shorter nested table.
const SITUP: &[u8] =
    include_bytes!("../../../../../../protocol/tests/fixtures/equipment/fitness-situp.bin");
/// Stock request for animated rest on furniture.
const REST: &[u8] = include_bytes!("../../../../../../protocol/tests/fixtures/equipment/rest.bin");

/// Exercises the same dispatch and fallback used by the game tick.
///
/// # Errors
///
/// Propagates setup, profile encoding, packet parsing or delivery failures.
///
/// # Panics
///
/// Fails on acceptance, untrusted labels, policy execution, state changes,
/// a missing rejection or effects visible to another session.
#[test]
fn fitness_rest_refusal() -> anyhow::Result<()> {
    let mut hub = Hub {
        action_names: crate::test_registry::registry().actions.clone(),
        ..Hub::default()
    };
    let (a, mut alice) = member(&mut hub, "Alice", 4, 100.0)?;
    let (_, bob) = member(&mut hub, "Bob", 0, 101.0)?;
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |_, _| panic!("unsupported action reached policy"));
    let saved = hub.members[&a]
        .inventory
        .as_ref()
        .unwrap()
        .1
        .to_character()?;
    for (body, reference, label) in [
        (BURPEES, 17, "ISFitnessAction"),
        (SITUP, 18, "ISFitnessAction"),
        (REST, 19, "ISRestAction"),
    ] {
        let Packet::TimedRequest { kind, .. } = Packet::decode(body, Source::Client)? else {
            panic!("expected a timed request");
        };
        assert_eq!(hub.action_names.label(kind), label);
        assert!(hub.dispatch(a, body).is_err());
        hub.decline_request(a, body);
        let reply = alice.delivery.rx.try_recv()?;
        assert!(matches!(reply.mode, Mode::Ordered(Channel(1))));
        assert_eq!(&*reply.body, &[0x86, 0, 122, reference, 0, 0, 4]);
        assert!(alice.delivery.rx.is_empty());
    }
    let truncated = &BURPEES[..BURPEES.len() - 1];
    assert!(hub.dispatch(a, truncated).is_err());
    hub.decline_request(a, truncated);
    assert!(alice.delivery.rx.is_empty());
    assert!(alice.delivery.effects_rx.is_empty());
    assert!(bob.delivery.rx.is_empty());
    assert!(bob.delivery.effects_rx.is_empty());
    assert_eq!(
        hub.members[&a]
            .inventory
            .as_ref()
            .unwrap()
            .1
            .to_character()?,
        saved
    );
    Ok(())
}
