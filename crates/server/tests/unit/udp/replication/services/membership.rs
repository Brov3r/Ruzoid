//! Durable membership, invitation identity and faction channel isolation.

use super::*;
use crate::{events::Decision, udp::auth::Work};
use rusqlite::Connection;
use std::sync::atomic::{AtomicUsize, Ordering};

#[path = "revision.rs"]
mod revision;

/// Borrows the sanitized faction `sample` captured during N.
macro_rules! faction_sample {
    ($sample:literal) => {
        include_bytes!(concat!(
            "../../../../../../protocol/tests/fixtures/social-faction-",
            $sample,
            ".bin"
        ))
        .as_slice()
    };
}

/// Loads the two fixture accounts and their founder-only group into a live hub.
///
/// # Errors
///
/// Propagates schema, setup and initial replay errors.
fn union() -> anyhow::Result<(Connection, Hub)> {
    let (db, _) = faction_world()?;
    db.execute_batch(
        "UPDATE players SET username='Neighbor' WHERE id=1;
         UPDATE players SET username='Reader' WHERE id=5;
         INSERT INTO factions VALUES(17,1,'Union','union');",
    )?;
    let hub = Hub {
        factions: factions::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    Ok((db, hub))
}

/// Runs one already accepted group change on `db` and returns the result to `hub`.
///
/// # Errors
///
/// Reports an absent or unrelated worker request.
fn commit(hub: &mut Hub, db: &Connection) -> anyhow::Result<()> {
    let (jobs, mut pending) = mpsc::channel(1);
    hub.settle_factions(&jobs, 17);
    let Work::Faction(job) = pending.try_recv()? else {
        anyhow::bail!("unexpected non-faction job");
    };
    job.run(db);
    hub.settle_factions(&jobs, 17);
    Ok(())
}

/// Replays the captured tag, offer and acceptance, then restores one shared channel.
///
/// # Errors
///
/// Propagates fixture, transaction and delivery errors.
///
/// # Panics
///
/// Fails on an early disclosure, a stale offer, an extra join or nonmember chat access.
#[test]
fn faction_membership_flow() -> anyhow::Result<()> {
    let (db, mut hub) = union()?;
    let (host, mut owner) = member(&mut hub, "Neighbor", 0, 100.0)?;
    let (reader, mut guest) = member(&mut hub, "Reader", 4, 101.0)?;
    let (observer, mut third) = member(&mut hub, "Third", 8, 102.0)?;
    let (tx, _) = mpsc::channel(1);
    hub.settle_factions(&tx, 17);
    let join = social::join(ChatId(6), Kind::Faction, None)?;
    assert_eq!(&*owner.delivery.rx.try_recv()?.body, join);
    assert_eq!(&*owner.delivery.rx.try_recv()?.body, &**MAIN_TAB);
    for who in [&mut owner, &mut guest, &mut third] {
        assert_eq!(
            &*who.delivery.rx.try_recv()?.body,
            faction_sample!("initial")
        );
    }

    let tag = faction_sample!("tag");
    let offer = faction_sample!("invite");
    let accept = faction_sample!("accept");
    assert!(hub.dispatch(observer, tag).is_err());
    assert!(hub.dispatch(observer, offer).is_err());
    assert!(hub.dispatch(reader, accept).is_err());
    hub.dispatch(host, tag)?;
    assert!(owner.delivery.rx.is_empty());
    commit(&mut hub, &db)?;
    for who in [&mut owner, &mut guest, &mut third] {
        assert_eq!(
            &*who.delivery.rx.try_recv()?.body,
            faction_sample!("tagged")
        );
    }
    hub.dispatch(host, offer)?;
    assert_eq!(&*guest.delivery.rx.try_recv()?.body, offer);
    assert!(hub.dispatch(host, offer).is_err());
    assert!(hub.dispatch(observer, accept).is_err());
    assert!(owner.delivery.rx.is_empty() && third.delivery.rx.is_empty());
    hub.dispatch(reader, accept)?;
    assert!(hub.dispatch(reader, accept).is_err());
    assert_eq!(hub.members[&reader].mailbox.kind(ChatId(6)), None);
    assert!(guest.delivery.rx.is_empty());
    commit(&mut hub, &db)?;
    assert_eq!(&*guest.delivery.rx.try_recv()?.body, join);
    assert_eq!(&*guest.delivery.rx.try_recv()?.body, &**MAIN_TAB);
    for who in [&mut owner, &mut guest, &mut third] {
        assert_eq!(
            &*who.delivery.rx.try_recv()?.body,
            faction_sample!("members")
        );
        assert_eq!(&*who.delivery.rx.try_recv()?.body, accept);
        assert!(who.delivery.rx.is_empty());
    }
    assert!(hub.dispatch(reader, accept).is_err());
    let message = social::message(ChatId(6), Kind::Faction, "Reader", "ready")?;
    let mut request = message.clone();
    request[2] = 16;
    assert!(hub.dispatch(observer, &request).is_err());
    hub.dispatch(reader, &request)?;
    assert_eq!(&*owner.delivery.rx.try_recv()?.body, message);
    assert!(third.delivery.rx.is_empty() && guest.delivery.rx.is_empty());

    let mut restored = Hub {
        factions: factions::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    let (reader, mut guest) = member(&mut restored, "Reader", 4, 101.0)?;
    let (_, mut owner) = member(&mut restored, "Neighbor", 0, 100.0)?;
    restored.settle_factions(&tx, 17);
    for who in [&mut owner, &mut guest] {
        assert_eq!(&*who.delivery.rx.try_recv()?.body, join);
        assert_eq!(&*who.delivery.rx.try_recv()?.body, &**MAIN_TAB);
        assert_eq!(
            &*who.delivery.rx.try_recv()?.body,
            faction_sample!("members")
        );
    }
    assert!(
        restored
            .dispatch(reader, b"\x86\0\xfc\0\x04Tree\0\x06Reader")
            .is_err()
    );
    Ok(())
}

/// Checks decline by policy, SQL failure, departure and replay after either generation leaves.
///
/// # Errors
///
/// Propagates schema, worker and valid invitation failures.
///
/// # Panics
///
/// Fails if a failed or stale approval creates membership, channel access or a success reply.
#[test]
fn faction_membership_denied() -> anyhow::Result<()> {
    for scenario in ["veto", "failure", "leave-before", "leave-after", "stale"] {
        let (db, mut hub) = union()?;
        if scenario == "veto" {
            Arc::get_mut(&mut hub.events)
                .unwrap()
                .before(0, |event, _| {
                    if matches!(event.action, Action::FactionAccept(_)) {
                        Decision::Cancel
                    } else {
                        Decision::Allow
                    }
                });
        }
        let (host, _owner) = member(&mut hub, "Neighbor", 0, 100.0)?;
        let (reader, mut guest) = member(&mut hub, "Reader", 4, 101.0)?;
        let (tx, mut rx) = mpsc::channel(1);
        hub.settle_factions(&tx, 17);
        guest.delivery.rx.try_recv()?;
        hub.dispatch(host, faction_sample!("invite"))?;
        guest.delivery.rx.try_recv()?;
        if scenario == "stale" {
            hub.leave(host);
            assert!(hub.dispatch(reader, faction_sample!("accept")).is_err());
        } else {
            hub.dispatch(reader, faction_sample!("accept"))?;
        }
        if scenario == "leave-before" {
            hub.leave(host);
        }
        hub.settle_factions(&tx, 17);
        if matches!(scenario, "failure" | "leave-after") {
            let Work::Faction(job) = rx.try_recv()? else {
                panic!("missing pending membership");
            };
            if scenario == "failure" {
                db.execute_batch("CREATE TRIGGER stop BEFORE INSERT ON faction_members BEGIN SELECT RAISE(ABORT,'full'); END;")?;
            } else {
                hub.leave(reader);
            }
            job.run(&db);
            hub.settle_factions(&tx, 17);
        }
        assert!(rx.is_empty() && guest.delivery.rx.is_empty());
        assert_eq!(
            db.query_row("SELECT count(*) FROM faction_members", [], |row| row
                .get::<_, i64>(0))?,
            i64::from(scenario == "leave-after")
        );
        if let Some(actor) = hub.members.get(&reader) {
            assert_eq!(actor.mailbox.faction, None);
        }
    }
    Ok(())
}

/// Counts cancelled tag and invitation actions without sharing counters with other tests.
static VETOES: AtomicUsize = AtomicUsize::new(0);

/// A pending tag reservation blocks aliases, and a veto suppresses both write and offer.
///
/// # Errors
///
/// Propagates schema, routing and valid tag submission errors.
///
/// # Panics
///
/// Fails on case aliases, double decisions or published cancelled proposals.
#[test]
fn faction_membership_tag_conflicts() -> anyhow::Result<()> {
    let (db, _) = union()?;
    db.execute_batch(
        "INSERT INTO players VALUES(9,'Third'); INSERT INTO characters VALUES(9,17,0);
        INSERT INTO factions VALUES(17,9,'Other','other');",
    )?;
    let mut hub = Hub {
        factions: factions::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    let (host, _owner) = member(&mut hub, "Neighbor", 0, 100.0)?;
    let (_, mut guest) = member(&mut hub, "Reader", 4, 101.0)?;
    let (other, _third) = member(&mut hub, "Third", 8, 102.0)?;
    let (tx, mut rx) = mpsc::channel(1);
    hub.settle_factions(&tx, 17);
    let conflict = b"\x86\0\xf9\0\x05Other\x01\0\x03grn\xff\0\xff\0";
    hub.dispatch(host, faction_sample!("tag"))?;
    assert!(hub.dispatch(other, conflict).is_err());
    commit(&mut hub, &db)?;
    assert!(hub.dispatch(other, conflict).is_err());
    let events = Arc::get_mut(&mut hub.events).unwrap();
    events.before(0, |_, _| Decision::Cancel);
    events.observe(|outcome| {
        if matches!(outcome, Outcome::Cancelled(_)) {
            VETOES.fetch_add(1, Ordering::Relaxed);
        }
    });
    while guest.delivery.rx.try_recv().is_ok() {}
    hub.dispatch(host, faction_sample!("invite"))?;
    hub.dispatch(other, b"\x86\0\xf9\0\x05Other\x01\0\x03YEL\xff\0\xff\0")?;
    hub.settle_factions(&tx, 17);
    assert!(guest.delivery.rx.is_empty() && rx.try_recv().is_err());
    assert_eq!(VETOES.load(Ordering::Relaxed), 2);
    Ok(())
}
