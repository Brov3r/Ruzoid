//! Private command routing, authorization and delivery outcomes.

use super::*;
use crate::events::Decision;
use std::sync::atomic::AtomicUsize;

/// Complete ID 113 request for the local command list.
const HELP: &[u8] = b"\x86\x00\x71\x00\x05/help";

/// Checks private replies, server authorship, fixed refusals and the chat budget.
///
/// # Errors
///
/// Propagates setup, dispatch, encoding or mailbox errors.
///
/// # Panics
///
/// Fails on an unexpected reply, invented privilege, reflected input, extra
/// decision, unbounded delivery or disclosure to another session.
#[test]
fn private_replies() -> anyhow::Result<()> {
    /// Allowed commands applied by this test, excluding unavailable requests.
    static APPLIED: AtomicUsize = AtomicUsize::new(0);
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "Alice", 0, 100.0)?;
    let (_, bob) = member(&mut hub, "Bob", 4, 101.0)?;
    Arc::get_mut(&mut hub.events).unwrap().observe(|notice| {
        assert!(matches!(
            notice,
            Outcome::Applied(Event {
                action: Action::Command,
                ..
            })
        ));
        APPLIED.fetch_add(1, Ordering::Relaxed);
    });
    let version = format!(
        "Ruzoid {} (Project Zomboid Build {})",
        env!("CARGO_PKG_VERSION"),
        protocol::login::VERSION
    );
    let refusal = "Command unavailable. Type /help for available commands.";
    for (request, text) in [
        (HELP, "Available commands: /help, /version"),
        (b"\x86\x00\x71\x00\x08/version", version.as_str()),
        (b"\x86\x00\x71\x00\x08/players", refusal),
        (
            include_bytes!("../../../../../../protocol/tests/fixtures/objects-command.bin"),
            refusal,
        ),
    ] {
        hub.dispatch(a, request)?;
        let notice = alice.delivery.rx.try_recv()?;
        assert!(matches!(notice.mode, Mode::Reliable));
        assert_eq!(notice.subject, None);
        assert_eq!(
            &*notice.body,
            social::message(ChatId(5), Kind::Server, "Server", text)?
        );
    }
    assert!(hub.dispatch(a, HELP).is_err());
    assert_eq!(APPLIED.load(Ordering::Relaxed), 2);
    assert!(alice.delivery.rx.is_empty());
    assert!(bob.delivery.rx.is_empty());
    Ok(())
}

/// Invalid and expired requests bypass policy while cancellation is final.
///
/// # Errors
///
/// Propagates setup or dispatch errors for a valid command.
///
/// # Panics
///
/// Fails if a listener can edit input, a veto produces a reply or invalid
/// input reaches a policy.
#[test]
fn cancelled_and_stale() -> anyhow::Result<()> {
    /// Cancellation notices delivered to this test's observer.
    static CANCELLED: AtomicUsize = AtomicUsize::new(0);
    let mut hub = Hub::default();
    let (a, alice) = member(&mut hub, "Alice", 0, 100.0)?;
    let events = Arc::get_mut(&mut hub.events).unwrap();
    events.before(0, |event, edit| {
        assert_eq!(event.action, Action::Command);
        assert!(matches!(edit, Edit::None));
        Decision::Cancel
    });
    events.observe(|notice| match notice {
        Outcome::Cancelled(_) => {
            CANCELLED.fetch_add(1, Ordering::Relaxed);
        }
        Outcome::Left(_) => {}
        _ => panic!("unexpected command outcome"),
    });
    assert!(hub.dispatch(a, b"\x86\x00\x71\x00\x05/help!").is_err());
    hub.dispatch(a, HELP)?;
    hub.leave(a);
    assert!(hub.dispatch(a, HELP).is_err());
    assert_eq!(CANCELLED.load(Ordering::Relaxed), 1);
    assert!(alice.delivery.rx.is_empty());
    Ok(())
}

/// A disconnected receiver must not generate a successful execution notice.
///
/// # Errors
///
/// Propagates character setup errors.
///
/// # Panics
///
/// Fails if dispatch reports success or the observer misses the queue failure.
#[test]
fn closed_mailbox() -> anyhow::Result<()> {
    /// Rejected actions observed by this test after closing the receiver.
    static REJECTED: AtomicUsize = AtomicUsize::new(0);
    let mut hub = Hub::default();
    let (a, mut alice) = member(&mut hub, "Alice", 0, 100.0)?;
    alice.delivery.rx.close();
    Arc::get_mut(&mut hub.events).unwrap().observe(|notice| {
        assert!(matches!(notice, Outcome::Rejected(_)));
        REJECTED.fetch_add(1, Ordering::Relaxed);
    });
    assert!(hub.dispatch(a, HELP).is_err());
    assert_eq!(REJECTED.load(Ordering::Relaxed), 1);
    Ok(())
}
