//! Source-derived public map actions through the tick and a real SQLite worker.

use super::*;
use crate::{events::Decision, udp::auth::Work};
use protocol::symbols::{Operation, SymbolId};
use rusqlite::Connection;
use std::cell::RefCell;

thread_local! {
    /// Read-only receipts for the current test's authenticated map actions.
    static RECEIPTS:RefCell<Vec<Outcome>>=const{RefCell::new(Vec::new())};
}

/// Creates two accounts and an active directory in one in-memory world.
///
/// # Errors
///
/// Propagates schema, account and startup validation errors.
fn scene() -> anyhow::Result<(Connection, Hub)> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
      CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
      INSERT INTO players VALUES(1,'Ann'),(5,'Bob');",
    )?;
    let mut hub = Hub {
        symbols: symbols::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    RECEIPTS.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut hub.events)
        .ok_or_else(|| anyhow::anyhow!("shared event policy"))?
        .observe(|outcome| {
            if matches!(
                outcome,
                Outcome::Applied(Event {
                    action: Action::MapSymbol(_),
                    ..
                }) | Outcome::Cancelled(Event {
                    action: Action::MapSymbol(_),
                    ..
                }) | Outcome::Rejected(Event {
                    action: Action::MapSymbol(_),
                    ..
                })
            ) {
                RECEIPTS.with_borrow_mut(|v| v.push(outcome));
            }
        });
    Ok((db, hub))
}

/// Returns a public House symbol request for Ann at X 10, Y 12.
fn addition() -> Vec<u8> {
    let mut body = vec![134, 0, 119, 3, 0, 0, 0, 0, 0, 0, 3, 65, 110, 110, 1, 1];
    for number in [10_f32, 12., 0.5, 0.5, 0.666, 0.] {
        body.extend(number.to_be_bytes());
    }
    body.extend([255, 0, 0, 255, 1, 3, 0, 5]);
    body.extend(b"House");
    body
}

/// Runs pending SQL work from `hub` on `db` and returns the job count.
///
/// # Errors
///
/// Rejects unrelated work in this isolated simulation.
fn settle(hub: &mut Hub, db: &mut Connection) -> anyhow::Result<usize> {
    let (tx, mut rx) = mpsc::channel(8);
    hub.settle_symbols(&tx);
    let mut count = 0;
    while let Ok(work) = rx.try_recv() {
        let Work::Symbol(job) = work else {
            anyhow::bail!("unexpected work type")
        };
        job.run(db);
        count += 1;
    }
    hub.settle_symbols(&tx);
    Ok(count)
}

/// Verifies introduction, deduplication, asymmetric edit, replay and privacy.
///
/// # Errors
///
/// Propagates admission, SQLite, routing and transport errors.
///
/// # Panics
///
/// Fails on stale metadata, unauthorized modification, duplicate policy,
/// a reply before commit or persistence across the wrong world reset.
#[test]
fn public_symbol_lifecycle() -> anyhow::Result<()> {
    let (mut db, mut hub) = scene()?;
    let (owner, mut alice) = member(&mut hub, "Ann", 0, 100.)?;
    let (other, mut bob) = member(&mut hub, "Bob", 4, 900.)?;
    let add = addition();
    assert!(hub.dispatch(other, &add).is_err());
    hub.dispatch(owner, &add)?;
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    assert_eq!(settle(&mut hub, &mut db)?, 1);
    let mut published = add.clone();
    published[8] = 1;
    for viewer in [&mut alice, &mut bob] {
        let update = viewer.delivery.rx.try_recv()?;
        assert!(matches!(update.mode, Mode::Ordered(Channel(0))));
        assert_eq!(&*update.body, published);
    }
    hub.dispatch(owner, &add)?;
    assert_eq!(settle(&mut hub, &mut db)?, 0);
    let mut change = vec![134, 0, 119, 5, 0, 0, 0, 0, 1];
    published[16..20].copy_from_slice(&13_f32.to_be_bytes());
    change.extend(&published[16..]);
    assert!(hub.dispatch(other, &change).is_err());
    hub.dispatch(owner, &change)?;
    assert_eq!(settle(&mut hub, &mut db)?, 1);
    let expected = [&change[..9], &published[5..15], &published[16..]].concat();
    for viewer in [&mut alice, &mut bob] {
        assert_eq!(&*viewer.delivery.rx.try_recv()?.body, expected);
    }
    RECEIPTS.with_borrow(|v| assert_eq!(v.len(), 2));
    let mut reloaded = Hub {
        symbols: symbols::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    let (owner, mut returning) = member(&mut reloaded, "Ann", 0, 101.)?;
    let (other, mut reader) = member(&mut reloaded, "Bob", 4, 800.)?;
    assert_eq!(settle(&mut reloaded, &mut db)?, 0);
    assert_eq!(&*reader.delivery.rx.try_recv()?.body, published);
    assert_eq!(&*returning.delivery.rx.try_recv()?.body, published);
    let hide = [134, 0, 119, 6, 0, 0, 0, 1];
    assert!(reloaded.dispatch(other, &hide).is_err());
    reloaded.dispatch(owner, &hide)?;
    assert_eq!(settle(&mut reloaded, &mut db)?, 1);
    assert_eq!(&*reader.delivery.rx.try_recv()?.body, hide);
    assert_eq!(&*returning.delivery.rx.try_recv()?.body, hide);
    assert!(reloaded.dispatch(owner, &hide).is_err());
    reloaded.dispatch(owner, &add)?;
    assert_eq!(settle(&mut reloaded, &mut db)?, 1);
    assert_eq!(returning.delivery.rx.try_recv()?.body[8], 2);
    let mut separate = Hub {
        symbols: symbols::Directory::load(&db, 18)?,
        ..Hub::default()
    };
    let (_, guest) = member(&mut separate, "Bob", 4, 800.)?;
    settle(&mut separate, &mut db)?;
    assert!(guest.delivery.rx.is_empty());
    let delete = [134, 0, 119, 4, 0, 0, 0, 2];
    reloaded.dispatch(owner, &delete)?;
    assert_eq!(settle(&mut reloaded, &mut db)?, 1);
    assert_eq!(&*returning.delivery.rx.try_recv()?.body, delete);
    assert_eq!(
        db.query_row("SELECT count(*) FROM world_map_icons", [], |row| row
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}

/// Checks vetoes, unsupported textures, departure and storage failure.
///
/// # Errors
///
/// Propagates setup, routing and database errors.
///
/// # Panics
///
/// Fails on early acceptance, missed outcomes or changes after cancellation.
#[test]
fn public_symbol_rollback() -> anyhow::Result<()> {
    let (mut db, mut hub) = scene()?;
    let (owner, mut viewer) = member(&mut hub, "Ann", 0, 100.)?;
    let mut invalid = addition();
    invalid[48..].copy_from_slice(b"Bogus");
    assert!(hub.dispatch(owner, &invalid).is_err());
    hub.dispatch(owner, &addition())?;
    hub.leave(owner);
    assert_eq!(settle(&mut hub, &mut db)?, 0);
    let event = Event {
        session: owner,
        action: Action::MapSymbol(Operation::Add),
    };
    RECEIPTS.with_borrow(|v| assert_eq!(v.as_slice(), [Outcome::Rejected(event)]));
    assert!(viewer.delivery.rx.try_recv().is_err());
    let (owner, alice) = member(&mut hub, "Ann", 0, 100.)?;
    db.execute_batch("CREATE TRIGGER forbid_add BEFORE INSERT ON world_map_icons BEGIN SELECT RAISE(ABORT,'test failure'); END;")?;
    hub.dispatch(owner, &addition())?;
    assert_eq!(settle(&mut hub, &mut db)?, 1);
    assert!(alice.delivery.rx.is_empty());
    db.execute_batch("DROP TRIGGER forbid_add;")?;
    hub.dispatch(owner, &addition())?;
    assert_eq!(settle(&mut hub, &mut db)?, 1);
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |event, _| {
            if matches!(
                event.action,
                Action::MapSymbol(Operation::Remove(SymbolId(1)))
            ) {
                Decision::Cancel
            } else {
                Decision::Allow
            }
        });
    hub.dispatch(owner, &[134, 0, 119, 4, 0, 0, 0, 1])?;
    assert_eq!(settle(&mut hub, &mut db)?, 0);
    RECEIPTS.with_borrow(|v| {
        assert!(matches!(
            v.as_slice(),
            [
                Outcome::Rejected(_),
                Outcome::Rejected(_),
                Outcome::Applied(_),
                Outcome::Cancelled(_)
            ]
        ))
    });
    assert_eq!(
        db.query_row("SELECT count(*) FROM world_map_icons", [], |row| row
            .get::<_, i64>(0))?,
        1
    );
    db.execute("UPDATE world_map_icons SET icon=zeroblob(33)", [])?;
    assert!(symbols::Directory::load(&db, 17).is_err());
    Ok(())
}

/// Paces startup snapshots and commits a submitted change after departure.
///
/// # Errors
///
/// Propagates schema, setup, worker and delivery failures.
///
/// # Panics
///
/// Fails on replay order inversion, extra submissions or notification before commit.
#[test]
fn public_symbol_pressure_and_departure() -> anyhow::Result<()> {
    let (mut db, mut hub) = scene()?;
    for x in 20..27_u16 {
        let mut bytes = addition();
        bytes[16..20].copy_from_slice(&f32::from(x).to_be_bytes());
        db.execute(
            "INSERT INTO world_map_icons(reset_id,owner_id,icon) VALUES(17,1,?1)",
            [&bytes[16..]],
        )?;
    }
    hub.symbols = symbols::Directory::load(&db, 17)?;
    let (owner, mut viewer) = member(&mut hub, "Ann", 0, 100.)?;
    let (tx, mut rx) = mpsc::channel(1);
    let hold = tx.try_reserve().unwrap();
    let mailbox = &hub.members[&owner].mailbox;
    for _ in 0..mailbox.tx.capacity() {
        assert!(mailbox.inventory(Arc::from([1_u8]), 0));
    }
    hub.dispatch(owner, &addition())?;
    hub.settle_symbols(&tx);
    while let Ok(message) = viewer.delivery.rx.try_recv() {
        assert_eq!(&*message.body, &[1]);
    }
    hub.settle_symbols(&tx);
    for id in 1..=4 {
        assert_eq!(viewer.delivery.rx.try_recv()?.body[8], id);
    }
    assert!(viewer.delivery.rx.is_empty());
    assert!(rx.is_empty());
    RECEIPTS.with_borrow(|v| assert!(v.is_empty()));
    drop(hold);
    hub.settle_symbols(&tx);
    for id in 5..=7 {
        assert_eq!(viewer.delivery.rx.try_recv()?.body[8], id);
    }
    let Work::Symbol(job) = rx.try_recv()? else {
        anyhow::bail!("unexpected work type")
    };
    hub.leave(owner);
    let (_, mut late) = member(&mut hub, "Bob", 4, 900.)?;
    job.run(&mut db);
    hub.settle_symbols(&tx);
    hub.settle_symbols(&tx);
    for id in 1..=8 {
        assert_eq!(late.delivery.rx.try_recv()?.body[8], id);
    }
    assert!(late.delivery.rx.is_empty() && viewer.delivery.rx.is_empty() && rx.is_empty());
    RECEIPTS.with_borrow(|v| assert!(matches!(v.as_slice(), [Outcome::Applied(_)])));
    Ok(())
}
