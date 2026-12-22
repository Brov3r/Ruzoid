//! Priority, final vetoes and immutable observations on the owning thread.

use super::*;
use std::cell::RefCell;

thread_local! {
    /// Per-test outcomes, isolated from other test workers.
    static NOTICES:RefCell<Vec<Notice>>=const{RefCell::new(Vec::new())};
}

/// Returns a manager recording final outcomes for this test only.
fn observing() -> EventManager {
    let mut manager = EventManager::default();
    NOTICES.with_borrow_mut(Vec::clear);
    manager.observe(|notice| NOTICES.with_borrow_mut(|v| v.push(notice)));
    manager
}

/// A cancellation short-circuits all later policies and the proposed effect.
///
/// # Panics
///
/// Fails if admission executes, a veto is removed or an observer runs twice.
#[test]
fn login_denial_is_final() {
    let event = Event {
        session: SessionId(1),
        action: Action::Admission(PlayerId(7)),
    };
    let mut manager = observing();
    manager.before(100, |_, _| panic!("listener after veto"));
    manager.before(-1, |_, _| Decision::Cancel);
    assert_eq!(
        manager.run::<()>(event, || panic!("login after veto")),
        Ok(())
    );
    NOTICES.with_borrow(|v| assert_eq!(v.as_slice(), [Notice::Cancelled(event)]));
}

/// Handlers see previous edits and retain stable ordering at equal priority.
///
/// # Panics
///
/// Fails if registration order replaces priority or if the first edit is lost.
#[test]
fn edit_then_observe() {
    let event = Event {
        session: SessionId(7),
        action: Action::Chat(ChatId(1)),
    };
    let mut manager = observing();
    manager.before(10, |_, edit| {
        if let Edit::Text(text) = edit {
            text.push('b')
        }
        Decision::Allow
    });
    manager.before(-1, |_, edit| {
        if let Edit::Text(text) = edit {
            text.push('a')
        }
        Decision::Allow
    });
    manager.before(10, |_, edit| {
        if let Edit::Text(text) = edit {
            text.push('c')
        }
        Decision::Allow
    });
    let mut text = String::new();
    assert!(manager.permits(event, Edit::Text(&mut text)));
    assert_eq!(text, "abc");
    manager.emit(Notice::Applied(event));
    NOTICES.with_borrow(|v| assert_eq!(v.as_slice(), [Notice::Applied(event)]));
}
