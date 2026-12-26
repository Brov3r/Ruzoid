//! Checks active-time boundaries and deterministic replay of receiver batteries.

use super::*;

/// Verifies that every minute counts once despite clock pauses or a long restart.
///
/// # Panics
///
/// Fails on an invalid calibration, early report or divergence between live and replayed charge.
#[test]
fn calibrated_clock() {
    let mut live = Battery::new(0.755, 0.0001, Duration::ZERO).unwrap();
    assert!(!live.advance(Duration::from_millis(3749)));
    assert_eq!(live.charge(), 0.755);
    for minute in 1..=10 {
        let at = Duration::from_millis(minute * 3750);
        assert_eq!(live.advance(at), minute == 10);
        assert!(!live.advance(at));
    }
    let mut replayed = Battery::new(0.755, 0.0001, Duration::ZERO).unwrap();
    assert!(replayed.advance(Duration::from_millis(37500)));
    assert_eq!(replayed.charge(), live.charge());
    assert!(!live.advance(Duration::ZERO));
    assert_eq!(replayed.charge(), live.charge());
    assert!(live.advance(Duration::MAX));
    assert_eq!(live.charge(), 0.0);
    assert!(!live.advance(Duration::MAX));
}

/// Rejects invalid rates and checks percent crossing and final power loss.
///
/// # Panics
///
/// Fails if invalid data is accepted or exhaustion occurs before installation.
#[test]
fn exhaustion() {
    for invalid in [f32::NAN, f32::INFINITY, -1.0, 0.0, 1.01] {
        assert!(Battery::new(invalid, 0.125, Duration::ZERO).is_none());
        assert!(Battery::new(0.5, invalid, Duration::ZERO).is_none());
    }
    assert!(Battery::new(0.5, 0.00001, Duration::ZERO).is_none());
    let mut radio = Battery::new(0.25, 0.125, Duration::from_secs(15)).unwrap();
    assert!(!radio.advance(Duration::from_secs(18)));
    assert!(radio.advance(Duration::from_secs(19)));
    assert_eq!(radio.charge(), 0.125);
    assert!(radio.advance(Duration::from_secs(23)));
    assert_eq!(radio.charge(), 0.0);
    assert!(!radio.advance(Duration::from_secs(30)));
}
