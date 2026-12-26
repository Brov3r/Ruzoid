//! Two-party trade ownership, outbox atomicity, SQL rollback and audit history.

use super::*;
use crate::{
    profiles,
    udp::{auth::Work, replication::Viewer},
};
use protocol::{
    character::{Clothing, Definitions},
    equipment::ItemId,
};
use rusqlite::{Connection, params};
use std::sync::atomic::AtomicUsize;

/// Generation with online ID eight and account nine.
const A: SessionId = SessionId(108);
/// Generation with online ID four and account five.
const B: SessionId = SessionId(104);

/// Creates two independent saves with one distinct item each and accepts an invitation.
///
/// # Errors
///
/// Propagates fixture, inventory, database, dispatch and delivery failures.
///
/// # Panics
///
/// Fails on an incorrect member, missing inventory or incorrectly addressed acceptance.
fn open() -> anyhow::Result<(Hub, Connection, Viewer, Viewer)> {
    let mut hub = Hub::default();
    let mut defs = Definitions::default();
    defs.register_plain("Paperclip", 3407, 10)?;
    let defs = Arc::new(defs);
    hub.restore_cartons(Default::default(), defs.clone())?;
    let (a, mut alice) = member(&mut hub, "Alice", 8, 100.)?;
    let (b, mut bob) = member(&mut hub, "Bob", 4, 101.)?;
    assert_eq!((a, b), (A, B));
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY,username TEXT NOT NULL);
        INSERT INTO players VALUES(9,'Alice'),(5,'Bob');",
    )?;
    profiles::initialize(&db)?;
    for (session, item, x) in [(A, 101, 100), (B, 102, 101)] {
        let (owner, inv) = hub
            .members
            .get_mut(&session)
            .unwrap()
            .inventory
            .as_mut()
            .unwrap();
        inv.insert(Clothing::loot(ItemId(item), "Paperclip", &defs)?)?;
        db.execute(
            "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
            VALUES (?1,17,0,253,?2,100,0,?3)",
            params![owner.0, x, inv.to_character()?],
        )?;
    }
    hub.dispatch(A, REQUEST)?;
    bob.delivery.rx.try_recv()?;
    hub.dispatch(B, ACCEPT)?;
    let acceptance = alice.delivery.rx.try_recv()?;
    assert_eq!(&*acceptance.body, &[0x86, 1, 6, 0, 4, 0, 8]);
    assert!(matches!(acceptance.mode, Mode::Reliable));
    Ok((hub, db, alice, bob))
}

/// Returns a client `state` addressed to `target`.
fn agreement(target: u8, state: u8) -> [u8; 8] {
    [0x86, 1, 10, 0, 0, 0, target, state]
}

/// Returns an offer or withdrawal for `item` addressed to `target` according to `add`.
fn edit(target: u8, item: u8, add: bool) -> [u8; 11] {
    [
        0x86,
        1,
        if add { 8 } else { 9 },
        0,
        0,
        0,
        target,
        0,
        0,
        0,
        item,
    ]
}

/// Offers the first player's item on `hub`, optionally preparing a `swap`, and seals both sides.
///
/// # Errors
///
/// Propagates a rejected offer or agreement.
fn seal(hub: &mut Hub, swap: bool) -> anyhow::Result<()> {
    hub.dispatch(A, &edit(4, 101, true))?;
    if swap {
        hub.dispatch(B, &edit(8, 102, true))?;
    }
    hub.dispatch(A, &agreement(4, 1))?;
    hub.dispatch(B, &agreement(8, 1))?;
    Ok(())
}

/// Submits a single `hub` exchange, runs its job on `db` and collects the outcome.
///
/// # Errors
///
/// Propagates unexpected work or an absent job.
///
/// # Panics
///
/// Fails on a duplicate job or premature reservation release.
fn settle(hub: &mut Hub, db: &mut Connection) -> anyhow::Result<()> {
    let (tx, mut rx) = mpsc::channel(2);
    hub.settle_trades(&tx, 17);
    hub.settle_trades(&tx, 17);
    let Work::Trade(job) = rx.try_recv()? else {
        anyhow::bail!("unexpected database job")
    };
    assert!(rx.is_empty() && hub.items.has_pending(A) && hub.items.has_pending(B));
    job.run(db);
    hub.settle_trades(&tx, 17);
    assert!(!hub.items.has_pending(A) && !hub.items.has_pending(B));
    Ok(())
}

/// Checks a two-way settlement writes one durable journal entry and notifies each owner once.
///
/// # Errors
///
/// Propagates setup, validation, storage or delivery failure.
///
/// # Panics
///
/// Fails on an early success, repeated outcome, wrong item, reordered receipts or stale owner.
#[test]
fn bilateral_history() -> anyhow::Result<()> {
    /// Counts successful finalizations observed after the writer replies.
    static APPLIED: AtomicUsize = AtomicUsize::new(0);
    let (mut hub, mut db, mut alice, mut bob) = open()?;
    Arc::get_mut(&mut hub.events).unwrap().observe(|notice| {
        if matches!(
            notice,
            Outcome::Applied(Event {
                action: Action::TradeFinalize(B),
                ..
            })
        ) {
            APPLIED.fetch_add(1, Ordering::Relaxed);
        }
    });
    seal(&mut hub, true)?;
    for receiver in [&mut alice, &mut bob] {
        let offer = receiver.delivery.rx.try_recv()?;
        assert_eq!(&offer.body[..3], &[0x86, 1, 8]);
        assert!(matches!(offer.mode, Mode::Ordered(Channel(0))));
        assert_eq!(receiver.delivery.rx.try_recv()?.body[7], 1);
    }
    hub.dispatch(A, &agreement(4, 3))?;
    assert!(hub.dispatch(B, &agreement(8, 3)).is_err());
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    assert_eq!(APPLIED.load(Ordering::Relaxed), 0);
    settle(&mut hub, &mut db)?;
    assert_eq!(APPLIED.load(Ordering::Relaxed), 1);
    for (id, new, old, viewer) in [(A, 102, 101, &mut alice), (B, 101, 102, &mut bob)] {
        let (owner, inv) = hub.members[&id].inventory.as_ref().unwrap();
        assert!(inv.get(ItemId(new)).is_some() && inv.get(ItemId(old)).is_none());
        let saved: Vec<u8> = db.query_row(
            "SELECT character FROM characters WHERE player_id=?1",
            [owner.0],
            |r| r.get(0),
        )?;
        assert_eq!(saved, inv.to_character()?);
        for code in [126, 125] {
            let update = viewer.delivery.rx.try_recv()?;
            assert_eq!(update.body[2], code);
            assert!(matches!(update.mode, Mode::Ordered(Channel(1))));
        }
    }
    assert_eq!(
        &*bob.delivery.rx.try_recv()?.body,
        &[0x86, 1, 10, 0, 8, 0, 4, 3]
    );
    assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
    let mut rows=db.prepare("SELECT h.id,i.source_id,i.destination_id,i.item_id FROM trade_history h
        JOIN trade_items i ON i.trade_id=h.id WHERE h.reset_id=17 AND h.first_player=9 AND h.second_player=5
        AND h.completed_at>0 AND i.registry_id=3407 AND i.type_name='Base.Paperclip' ORDER BY i.item_id")?;
    let journal = rows
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(journal, [(1, 9, 5, 101), (1, 5, 9, 102)]);
    Ok(())
}

/// Checks rollback even if the second audit row fails after both character writes.
///
/// # Errors
///
/// Propagates setup or database errors outside the injected failure.
///
/// # Panics
///
/// Fails on a leaked item, journal entry or success reply.
#[test]
fn rollback_history() -> anyhow::Result<()> {
    let (mut hub, mut db, mut alice, mut bob) = open()?;
    db.execute_batch(
        "CREATE TRIGGER reject_second BEFORE INSERT ON trade_items WHEN NEW.item_id=102
        BEGIN SELECT RAISE(ABORT,'test rejection'); END;",
    )?;
    seal(&mut hub, true)?;
    hub.dispatch(A, &agreement(4, 3))?;
    settle(&mut hub, &mut db)?;
    for (id, item, viewer) in [(A, 101, &mut alice), (B, 102, &mut bob)] {
        let (owner, inv) = hub.members[&id].inventory.as_ref().unwrap();
        assert!(inv.get(ItemId(item)).is_some());
        let saved: Vec<u8> = db.query_row(
            "SELECT character FROM characters WHERE player_id=?1",
            [owner.0],
            |r| r.get(0),
        )?;
        assert_eq!(saved, inv.to_character()?);
        viewer.delivery.rx.try_recv()?;
        viewer.delivery.rx.try_recv()?;
        let refusal = viewer.delivery.rx.try_recv()?;
        assert_eq!((refusal.body[2], refusal.body[7]), (10, 0));
        assert!(viewer.delivery.rx.is_empty());
    }
    assert_eq!(
        db.query_row(
            "SELECT (SELECT count(*) FROM trade_items)+(SELECT count(*) FROM trade_history)",
            [],
            |r| r.get::<_, i32>(0)
        )?,
        0
    );
    Ok(())
}

/// Checks ownership, invalidated seals and policy cancellation without an inventory reservation.
///
/// # Errors
///
/// Propagates valid edit or fixture failure.
///
/// # Panics
///
/// Fails on a duplicate edit, stale agreement, forged target or veto side effect.
#[test]
fn agreement_invalidation() -> anyhow::Result<()> {
    let (mut hub, _db, _alice, bob) = open()?;
    assert!(hub.dispatch(A, &edit(12, 101, true)).is_err());
    seal(&mut hub, false)?;
    hub.dispatch(A, &edit(4, 101, true))?;
    hub.dispatch(A, &edit(4, 101, false))?;
    assert_eq!(bob.delivery.rx.len(), 3);
    assert!(hub.dispatch(A, &agreement(4, 3)).is_err());
    seal(&mut hub, false)?;
    hub.dispatch(B, &agreement(8, 2))?;
    assert!(hub.dispatch(A, &agreement(4, 3)).is_err());
    hub.dispatch(B, &agreement(8, 1))?;
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |event, _| {
            if matches!(event.action, Action::TradeFinalize(_)) {
                Decision::Cancel
            } else {
                Decision::Allow
            }
        });
    hub.dispatch(A, &agreement(4, 3))?;
    assert!(hub.trades.is_empty() && !hub.items.has_pending(A));
    assert!(hub.dispatch(A, &edit(4, 102, true)).is_err());
    assert!(hub.members[&B].mailbox.deal.is_none());
    Ok(())
}

/// Checks a denied finalization produces one refusal per peer and consumes both seals.
///
/// # Errors
///
/// Propagates fixture, negotiation and delivery failures.
///
/// # Panics
///
/// Fails if a denied seal can be replayed or either owner receives a success receipt.
#[test]
fn denied_settlement_consumes_agreement() -> anyhow::Result<()> {
    let (mut hub, _db, mut alice, mut bob) = open()?;
    seal(&mut hub, true)?;
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(0, |_, _| Decision::Cancel);
    hub.dispatch(A, &agreement(4, 3))?;
    assert!(hub.dispatch(B, &agreement(8, 3)).is_err());
    for (session, viewer) in [(A, &mut alice), (B, &mut bob)] {
        assert!(hub.members[&session].mailbox.deal.is_none());
        assert!(!hub.items.has_pending(session));
        viewer.delivery.rx.try_recv()?;
        viewer.delivery.rx.try_recv()?;
        let refusal = viewer.delivery.rx.try_recv()?;
        assert_eq!((refusal.body[2], refusal.body[7]), (10, 0));
        assert!(viewer.delivery.rx.is_empty());
    }
    Ok(())
}

/// Checks stale dispatch, backpressure and departure on both sides of worker submission.
///
/// # Errors
///
/// Propagates fixture, channel and database failures.
///
/// # Panics
///
/// Fails if a stale pair settles or a submitted gift disappears on disconnect.
#[test]
fn generation_and_capacity() -> anyhow::Result<()> {
    for submit in [false, true] {
        let (mut hub, mut db, _alice, _bob) = open()?;
        seal(&mut hub, false)?;
        let sender = hub.members[&B].mailbox.tx.clone();
        let held = sender
            .try_reserve_many(sender.capacity())
            .map_err(|_| Error::Length)?;
        assert!(hub.dispatch(A, &agreement(4, 3)).is_err());
        assert!(hub.trades.is_empty());
        drop(held);
        hub.dispatch(A, &agreement(4, 3))?;
        let (tx, mut rx) = mpsc::channel(1);
        if submit {
            hub.settle_trades(&tx, 17);
        }
        hub.leave(A);
        assert!(hub.dispatch(A, &agreement(4, 3)).is_err());
        if submit {
            let Work::Trade(job) = rx.try_recv()? else {
                anyhow::bail!("unexpected job")
            };
            job.run(&mut db);
        }
        hub.settle_trades(&tx, 17);
        assert!(rx.is_empty() && hub.trades.is_empty());
        assert_eq!(
            hub.members[&B]
                .inventory
                .as_ref()
                .unwrap()
                .1
                .get(ItemId(101))
                .is_some(),
            submit
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM trade_items", [], |r| r
                .get::<_, i32>(0))?,
            i32::from(submit)
        );
    }
    Ok(())
}

/// Checks an open exchange explains a disconnect once to the remaining owner.
///
/// # Errors
///
/// Propagates setup, feedback encoding or delivery failures.
///
/// # Panics
///
/// Fails on a wrong recipient, duplicate feedback or a settlement side effect.
#[test]
fn partner_departure() -> anyhow::Result<()> {
    let (mut hub, _db, alice, mut bob) = open()?;
    hub.leave(A);
    hub.leave(A);
    let close = bob.delivery.rx.try_recv()?;
    assert_eq!(&*close.body, &[0x86, 1, 10, 0, 8, 0, 4, 0]);
    let feedback = bob.delivery.rx.try_recv()?;
    let expected = protocol::objects::Response::Halo {
        player: OnlineId(4),
        text: "Trade cancelled. Your partner disconnected.",
        separator: "[br/]",
    };
    assert_eq!(&*feedback.body, expected.encode()?);
    assert!(matches!(feedback.mode, Mode::Reliable));
    assert!(hub.trades.is_empty() && !hub.items.has_pending(B));
    assert!(bob.delivery.rx.is_empty() && alice.delivery.rx.is_empty());
    Ok(())
}

/// Checks automatic window closure on distance and inventory changes before agreement.
///
/// # Errors
///
/// Propagates fixture, item removal and delivery failures.
///
/// # Panics
///
/// Fails if a stale pair survives or either peer receives duplicate cleanup.
#[test]
fn invalidated_pair() -> anyhow::Result<()> {
    for moving in [false, true] {
        let (mut hub, _db, mut alice, mut bob) = open()?;
        hub.dispatch(A, &edit(4, 101, true))?;
        bob.delivery.rx.try_recv()?;
        hub.recheck_trade(A);
        assert!(alice.delivery.rx.is_empty() && bob.delivery.rx.is_empty());
        let actor = hub.members.get_mut(&A).unwrap();
        if moving {
            actor.position[0] = 103.25;
        } else {
            actor.inventory.as_mut().unwrap().1.take(ItemId(101))?;
        }
        hub.recheck_trade(A);
        hub.recheck_trade(B);
        for (session, viewer, online, peer) in [(A, &mut alice, 8, 4), (B, &mut bob, 4, 8)] {
            assert!(hub.members[&session].mailbox.deal.is_none());
            assert_eq!(
                &*viewer.delivery.rx.try_recv()?.body,
                &[0x86, 1, 10, 0, peer, 0, online, 0]
            );
            assert!(viewer.delivery.rx.is_empty());
        }
    }
    Ok(())
}

/// Verifies distinct operator log entries for completion, cancellation and rollback.
///
/// # Errors
///
/// Propagates setup, dispatch, settlement and log capture failures.
///
/// # Panics
///
/// Fails on duplicate outcomes, missing item directions or exposed player names.
#[test]
fn operator_history() -> anyhow::Result<()> {
    let _silent = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::new());
    let (mut reader, writer) = std::io::pipe()?;
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .with_writer(std::sync::Mutex::new(writer))
        .finish();
    tracing::subscriber::with_default(subscriber, || -> anyhow::Result<()> {
        for rollback in [false, true] {
            let (mut hub, mut db, _alice, _bob) = open()?;
            if rollback {
                db.execute_batch(
                    "CREATE TRIGGER reject_trade BEFORE INSERT ON trade_history
                    BEGIN SELECT RAISE(ABORT,'test rejection'); END;",
                )?;
            }
            seal(&mut hub, true)?;
            hub.dispatch(A, &agreement(4, 3))?;
            settle(&mut hub, &mut db)?;
        }
        let (mut hub, _db, _alice, _bob) = open()?;
        hub.dispatch(A, CLOSE)?;
        Ok(())
    })?;
    let mut logs = String::new();
    std::io::Read::read_to_string(&mut reader, &mut logs)?;
    for outcome in ["trade completed", "trade cancelled", "trade failed"] {
        assert_eq!(logs.matches(outcome).count(), 1, "{logs}");
    }
    for detail in [
        "trade_id=1",
        "reset_id=17",
        "first_player_id=9",
        "second_player_id=5",
        "items_first_to_second=[(101, \"Base.Paperclip\")]",
        "items_second_to_first=[(102, \"Base.Paperclip\")]",
        "window_closed",
    ] {
        assert!(logs.contains(detail), "{logs}");
    }
    assert!(!logs.contains("Alice") && !logs.contains("Bob"));
    Ok(())
}
