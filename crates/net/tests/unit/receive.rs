//! Serial arithmetic at the 24-bit boundary.
use super::*;

/// A missing datagram at rollover remains admissible exactly once.
///
/// # Panics
///
/// Fails on an incorrect split gap, duplicate or stalled reliable window.
#[test]
fn rollover() {
    let mut history = History {
        next: MASK,
        ..History::default()
    };
    let (fresh, ranges) = history.admit(1).unwrap();
    assert!(fresh);
    assert_eq!(
        ranges,
        [
            Ack {
                first: DatagramId(0),
                last: DatagramId(0)
            },
            Ack {
                first: DatagramId(MASK),
                last: DatagramId(MASK)
            }
        ]
    );
    assert!(history.admit(MASK).unwrap().0);
    assert!(!history.admit(MASK).unwrap().0);
    let mut window = Window {
        next: MASK,
        ..Window::default()
    };
    assert!(window.admit(0).unwrap());
    assert!(window.admit(MASK).unwrap());
    assert_eq!(window.next, 1);
    assert!(!window.admit(MASK).unwrap());
}
