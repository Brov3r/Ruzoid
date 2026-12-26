//! Private world map preferences through real SQLite operations and the tick boundary.

use super::*;
use crate::{events::Decision, profiles::authors as storage, udp::auth::Work};
use rusqlite::Connection;
use std::sync::atomic::{AtomicUsize, Ordering};
use world::simulation::PlayerId;

/// Source-derived single-author request for the active account Other.
const HIDE: &[u8] = b"\x86\x00\x26\x01\x01\x00\x05Other";
/// Flag clearing the same name.
const SHOW: &[u8] = b"\x86\x00\x26\x00\x01\x00\x05Other";

/// Creates two known account rows and enables the map preferences service.
///
/// # Errors
///
/// Propagates an incompatible in-memory schema.
fn world_db() -> anyhow::Result<(Connection, Hub)> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
         CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
         INSERT INTO players VALUES(1,'ForestOwner'), (5,'Other');",
    )?;
    crate::profiles::initialize(&db)?;
    let hub = Hub {
        authors: Some(Default::default()),
        ..Hub::default()
    };
    Ok((db, hub))
}

/// Runs the ready jobs for `hub` on `db` and returns their count.
///
/// # Errors
///
/// Returns an error if another service enqueues work in this isolated test.
fn settle(hub: &mut Hub, db: &Connection) -> anyhow::Result<usize> {
    let (tx, mut rx) = mpsc::channel(8);
    hub.settle_authors(&tx, 17);
    let mut count = 0;
    while let Ok(item) = rx.try_recv() {
        let Work::Authors(job) = item else {
            anyhow::bail!("unexpected work type")
        };
        job.run(db);
        count += 1;
    }
    hub.settle_authors(&tx, 17);
    Ok(count)
}

/// Persists one author's flag and restores it privately with the author offline.
///
/// # Errors
///
/// Propagates setup, routing, worker and delivery failures.
///
/// # Panics
///
/// Fails on duplicate decisions, early outcomes, cross-viewer data or a wrong reset.
#[test]
fn owner_only_and_durable() -> anyhow::Result<()> {
    /// Successful row changes observed after the worker's reply.
    static APPLIED: AtomicUsize = AtomicUsize::new(0);
    let (db, mut hub) = world_db()?;
    Arc::get_mut(&mut hub.events).unwrap().observe(|notice| {
        if matches!(
            notice,
            Outcome::Applied(Event {
                action: Action::AuthorVisibility { .. },
                ..
            })
        ) {
            APPLIED.fetch_add(1, Ordering::Relaxed);
        }
    });
    let (owner, alice) = member(&mut hub, "ForestOwner", 0, 100.)?;
    let (target, bob) = member(&mut hub, "Other", 4, 900.)?;
    assert!(hub.dispatch(owner, HIDE).is_err());
    assert_eq!(settle(&mut hub, &db)?, 2);
    hub.dispatch(owner, HIDE)?;
    assert!(hub.dispatch(owner, HIDE).is_err());
    assert_eq!(APPLIED.load(Ordering::Relaxed), 0);
    assert_eq!(settle(&mut hub, &db)?, 1);
    hub.dispatch(owner, HIDE)?;
    assert_eq!(settle(&mut hub, &db)?, 0);
    assert_eq!(APPLIED.load(Ordering::Relaxed), 1);
    assert_eq!(
        storage::load(&db, 17, PlayerId(1))?,
        [(PlayerId(5), "Other".to_string())]
    );
    assert!(storage::load(&db, 17, PlayerId(5))?.is_empty());
    assert!(storage::load(&db, 18, PlayerId(1))?.is_empty());
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    hub.leave(owner);
    hub.leave(target);
    let (owner, mut returning) = member(&mut hub, "ForestOwner", 0, 100.)?;
    assert_eq!(settle(&mut hub, &db)?, 1);
    let replay = returning.delivery.rx.try_recv()?;
    assert_eq!(&*replay.body, HIDE);
    assert!(matches!(replay.mode, Mode::Ordered(Channel(0))));
    assert!(hub.dispatch(owner, SHOW).is_err());
    let (_, other) = member(&mut hub, "Other", 4, 900.)?;
    settle(&mut hub, &db)?;
    hub.dispatch(owner, SHOW)?;
    assert_eq!(settle(&mut hub, &db)?, 1);
    assert_eq!(APPLIED.load(Ordering::Relaxed), 2);
    assert!(storage::load(&db, 17, PlayerId(1))?.is_empty());
    assert!(returning.delivery.rx.is_empty() && other.delivery.rx.is_empty());
    Ok(())
}

/// Rejects stale sessions, malformed edits and policy vetoes without a write.
///
/// # Errors
///
/// Propagates storage setup, admissions and mailbox errors.
///
/// # Panics
///
/// Fails on extra decisions or a correction sent to the wrong viewer.
#[test]
fn authority_and_cancellation() -> anyhow::Result<()> {
    /// Validated edits vetoed by the installed policy.
    static CANCELLED: AtomicUsize = AtomicUsize::new(0);
    let (db, mut hub) = world_db()?;
    let events = Arc::get_mut(&mut hub.events).unwrap();
    events.before(0, |event, _| {
        if matches!(event.action, Action::AuthorVisibility { .. }) {
            Decision::Cancel
        } else {
            Decision::Allow
        }
    });
    events.observe(|notice| {
        if matches!(
            notice,
            Outcome::Cancelled(Event {
                action: Action::AuthorVisibility { .. },
                ..
            })
        ) {
            CANCELLED.fetch_add(1, Ordering::Relaxed);
        }
    });
    let (owner, mut alice) = member(&mut hub, "ForestOwner", 0, 100.)?;
    let (_, bob) = member(&mut hub, "Other", 4, 100.)?;
    settle(&mut hub, &db)?;
    assert!(hub.dispatch(SessionId(99), HIDE).is_err());
    for data in [
        &HIDE[..9],
        b"\x86\x00\x26\x01\x01\x00\x05other",
        b"\x86\x00\x26\x01\x02\x00\x05Other\x00\x05Other",
    ] {
        assert!(hub.dispatch(owner, data).is_err());
    }
    hub.dispatch(owner, HIDE)?;
    assert_eq!(CANCELLED.load(Ordering::Relaxed), 1);
    assert_eq!(&*alice.delivery.rx.try_recv()?.body, SHOW);
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    assert_eq!(settle(&mut hub, &db)?, 0);
    assert!(storage::load(&db, 17, PlayerId(1))?.is_empty());
    Ok(())
}

/// Rolls back optimistic edits on author departure and failed SQLite writes.
///
/// # Errors
///
/// Propagates database, admission and mailbox errors.
///
/// # Panics
///
/// Fails on an extra terminal event, an unauthorized write or a public correction.
#[test]
fn stale_target_and_write_failure() -> anyhow::Result<()> {
    /// Terminal decisions for author departure and storage failure.
    static REJECTED: AtomicUsize = AtomicUsize::new(0);
    let (db, mut hub) = world_db()?;
    Arc::get_mut(&mut hub.events).unwrap().observe(|notice| {
        if matches!(
            notice,
            Outcome::Rejected(Event {
                action: Action::AuthorVisibility { .. },
                ..
            })
        ) {
            REJECTED.fetch_add(1, Ordering::Relaxed);
        }
    });
    let (owner, mut alice) = member(&mut hub, "ForestOwner", 0, 100.)?;
    let (target, _bob) = member(&mut hub, "Other", 4, 100.)?;
    settle(&mut hub, &db)?;
    hub.dispatch(owner, HIDE)?;
    hub.leave(target);
    assert_eq!(settle(&mut hub, &db)?, 0);
    assert_eq!(&*alice.delivery.rx.try_recv()?.body, SHOW);
    let (_, returning) = member(&mut hub, "Other", 4, 100.)?;
    settle(&mut hub, &db)?;
    db.execute_batch("PRAGMA query_only=ON")?;
    hub.dispatch(owner, HIDE)?;
    assert_eq!(settle(&mut hub, &db)?, 1);
    assert_eq!(&*alice.delivery.rx.try_recv()?.body, SHOW);
    assert!(returning.delivery.rx.is_empty());
    assert_eq!(REJECTED.load(Ordering::Relaxed), 2);
    assert!(storage::load(&db, 17, PlayerId(1))?.is_empty());
    Ok(())
}

/// Preserves a submitted operation when its viewer departs during shutdown.
///
/// # Errors
///
/// Propagates setup, routing and worker errors.
///
/// # Panics
///
/// Fails on a missing or repeated outcome or a disclosure to another generation.
#[tokio::test]
async fn submitted_before_departure() -> anyhow::Result<()> {
    /// Committed operations observed while draining the worker.
    static FINISHED: AtomicUsize = AtomicUsize::new(0);
    let (db, mut hub) = world_db()?;
    Arc::get_mut(&mut hub.events).unwrap().observe(|notice| {
        if matches!(
            notice,
            Outcome::Applied(Event {
                action: Action::AuthorVisibility { .. },
                ..
            })
        ) {
            FINISHED.fetch_add(1, Ordering::Relaxed);
        }
    });
    let (owner, alice) = member(&mut hub, "ForestOwner", 0, 100.)?;
    let (_, bob) = member(&mut hub, "Other", 4, 101.)?;
    settle(&mut hub, &db)?;
    hub.dispatch(owner, HIDE)?;
    let (tx, mut rx) = mpsc::channel(1);
    hub.settle_authors(&tx, 17);
    let Work::Authors(job) = rx.try_recv()? else {
        anyhow::bail!("unexpected work type")
    };
    hub.leave(owner);
    job.run(&db);
    hub.drain_authors().await;
    hub.drain_authors().await;
    assert_eq!(FINISHED.load(Ordering::Relaxed), 1);
    assert_eq!(
        storage::load(&db, 17, PlayerId(1))?,
        [(PlayerId(5), "Other".to_string())]
    );
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    Ok(())
}

/// Checks the signed count boundary and bounded world storage on replay.
///
/// # Errors
///
/// Propagates setup, SQLite and structural decoding failures.
///
/// # Panics
///
/// Fails on truncation, excess account acceptance or disclosure to other viewers.
#[test]
fn private_page_boundaries() -> anyhow::Result<()> {
    let (db, mut hub) = world_db()?;
    db.execute_batch(
        "WITH RECURSIVE n(i) AS (SELECT 10 UNION ALL SELECT i+1 FROM n WHERE i<264)
        INSERT INTO players SELECT i,'Name'||i FROM n;
        INSERT INTO hidden_authors SELECT 17,1,id FROM players WHERE id BETWEEN 10 AND 263;",
    )?;
    assert!(storage::set(&db, 17, PlayerId(1), PlayerId(264), true).is_err());
    let (_, mut alice) = member(&mut hub, "ForestOwner", 0, 100.)?;
    let (_, bob) = member(&mut hub, "Other", 4, 100.)?;
    settle(&mut hub, &db)?;
    for name in ["Name10", "Name137"] {
        let page = alice.delivery.rx.try_recv()?;
        let fields = reference::decode(&page.body, Direction::Server)?;
        assert_eq!(fields.len(), 129);
        assert!(
            matches!(&fields[..3],[Value::Bool(true),Value::I8(127),Value::Utf(first)] if *first==name)
        );
    }
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    db.execute_batch("INSERT INTO hidden_authors VALUES(17,1,264)")?;
    assert!(storage::load(&db, 17, PlayerId(1)).is_err());
    Ok(())
}
