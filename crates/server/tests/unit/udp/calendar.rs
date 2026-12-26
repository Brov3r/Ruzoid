//! Migration, rollback and continuity of the active calendar.

use super::*;

/// Restores a prior world with no saved time and round-trips a value across midnight.
///
/// # Errors
///
/// Propagates an unexpected database or calendar error.
///
/// # Panics
///
/// Fails if rollback, a stale write, a different world or a reboot shifts the clock.
#[test]
fn migrate_and_resume() -> anyhow::Result<()> {
    let mut db = Connection::open_in_memory()?;
    let reset = crate::bootstrap::restore(&db)?.reset_id;
    let calendar = Calendar::load(&db, reset)?;
    assert_eq!(calendar.epoch, Duration::ZERO);
    let midnight = Duration::from_millis(3_375_125);
    let tx = db.transaction()?;
    save(&tx, reset, midnight)?;
    tx.commit()?;
    {
        let tx = db.transaction()?;
        assert!(save(&tx, reset, Duration::ZERO).is_err());
        assert!(save(&tx, reset + 1, midnight).is_err());
        save(&tx, reset, midnight + Duration::from_secs(3))?;
        tx.rollback()?;
    }
    assert!(Calendar::load(&db, reset + 1).is_err());
    let restored = Calendar::load(&db, reset)?;
    assert_eq!(restored.elapsed(Duration::ZERO), midnight);
    let time = crate::udp::entry::clock(restored.epoch, 0, 0)?;
    assert_eq!(time.day, 9);
    assert!((time.hour - 2.0 / 3600.0).abs() < 0.00001);
    db.execute("UPDATE world_clock SET elapsed_ms=?1", [i64::MAX])?;
    assert!(Calendar::load(&db, reset).is_err());
    Ok(())
}
