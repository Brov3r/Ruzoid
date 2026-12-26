//! Tick integration for source-derived faction changes without capture credit.

use super::*;
use protocol::social::Tag;

/// Returns a committed owner, two additional accounts and an existing color tag.
///
/// # Errors
///
/// Propagates setup and directory validation failures.
fn roster_world() -> anyhow::Result<(Connection, Hub)> {
    let (db, _) = union()?;
    db.execute_batch(
        "INSERT INTO players VALUES(9,'Third');
         INSERT INTO characters VALUES(9,17,0);
         INSERT INTO faction_members VALUES(17,1,5,1),(17,1,9,2);
         INSERT INTO faction_tags VALUES(17,1,'GRN','grn',4294967295);",
    )?;
    let hub = Hub {
        factions: factions::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    Ok((db, hub))
}

/// Owner-to-member transfer request using the primary test group.
const TRANSFER: &[u8] = b"\x86\0\xf8\0\x05Union\0\x06Reader";
/// Request to remove Reader from the original roster.
const REMOVE: &[u8] = b"\x86\0\xf7\0\x05Union\0\x06Reader";
/// Rename request from Union to Oak.
const RENAME: &[u8] = b"\x86\0\xfa\0\x05Union\0\x03Oak";
/// Dissolution addressed to the original title.
const DISBAND: &[u8] = b"\x86\0\xfb\0\x05Union";
/// Departure from the first shared faction channel.
const LEAVE: &[u8] = b"\x86\x01\x0f\0\0\0\x06\0\0\0\x04";

/// A transfer preserves member order and the channel, including across a rename and restart.
///
/// # Errors
///
/// Propagates setup, routing, transaction and delivery errors.
///
/// # Panics
///
/// Fails on stale ownership, early replies or incorrect tag, order, grants or title.
#[test]
fn faction_transfer_and_edited_title() -> anyhow::Result<()> {
    let (db, mut hub) = roster_world()?;
    Arc::get_mut(&mut hub.events)
        .unwrap()
        .before(1, |event, edit| {
            if let (Action::FactionChangeTitle, Edit::Text(title)) = (event.action, edit) {
                **title = "River".into();
            }
            Decision::Allow
        });
    let (host, mut owner) = member(&mut hub, "Neighbor", 0, 100.0)?;
    let (reader, mut guest) = member(&mut hub, "Reader", 4, 101.0)?;
    let (tx, _) = mpsc::channel(1);
    hub.settle_factions(&tx, 17);
    for who in [&mut owner, &mut guest] {
        while who.delivery.rx.try_recv().is_ok() {}
    }
    assert!(hub.dispatch(reader, TRANSFER).is_err());
    assert!(
        hub.dispatch(host, b"\x86\0\xf8\0\x05Union\0\x05Third")
            .is_err()
    );
    hub.dispatch(host, TRANSFER)?;
    assert!(hub.dispatch(host, DISBAND).is_err());
    assert!(owner.delivery.rx.is_empty() && guest.delivery.rx.is_empty());
    commit(&mut hub, &db)?;
    let tag = Tag {
        text: "GRN",
        color: u32::MAX,
    };
    let expected = social::faction("Union", "Reader", &["Third", "Neighbor"], Some(tag))?;
    for who in [&mut owner, &mut guest] {
        assert_eq!(&*who.delivery.rx.try_recv()?.body, expected);
        assert!(who.delivery.rx.is_empty());
    }
    assert!(hub.dispatch(host, RENAME).is_err());
    hub.dispatch(reader, RENAME)?;
    assert!(hub.dispatch(reader, DISBAND).is_err());
    commit(&mut hub, &db)?;
    for who in [&mut owner, &mut guest] {
        assert_eq!(
            &*who.delivery.rx.try_recv()?.body,
            b"\x86\0\xfa\0\x05Union\0\x05River"
        );
        assert!(who.delivery.rx.is_empty());
    }
    assert_eq!(
        hub.members[&host].mailbox.faction,
        hub.members[&reader].mailbox.faction
    );
    let mut restored = Hub {
        factions: factions::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    let (_, mut peer) = member(&mut restored, "Third", 8, 102.0)?;
    restored.settle_factions(&tx, 17);
    assert_eq!(
        &*peer.delivery.rx.try_recv()?.body,
        social::join(ChatId(6), Kind::Faction, None)?
    );
    assert_eq!(&*peer.delivery.rx.try_recv()?.body, &**MAIN_TAB);
    assert_eq!(
        &*peer.delivery.rx.try_recv()?.body,
        social::faction("River", "Reader", &["Third", "Neighbor"], Some(tag))?
    );
    Ok(())
}

/// Exercises both kinds of departure and verifies that channel loss is private and durable.
///
/// # Errors
///
/// Propagates setup, request and transaction errors.
///
/// # Panics
///
/// Fails on an unauthorized action, a missing correction or an incorrect surviving grant.
#[test]
fn faction_departure_and_disband() -> anyhow::Result<()> {
    for voluntary in [false, true] {
        let (db, mut hub) = roster_world()?;
        let (host, mut owner) = member(&mut hub, "Neighbor", 0, 100.0)?;
        let (reader, mut guest) = member(&mut hub, "Reader", 4, 101.0)?;
        let (third, mut peer) = member(&mut hub, "Third", 8, 102.0)?;
        let (tx, _) = mpsc::channel(1);
        hub.settle_factions(&tx, 17);
        for who in [&mut owner, &mut guest, &mut peer] {
            while who.delivery.rx.try_recv().is_ok() {}
        }
        assert!(hub.dispatch(third, REMOVE).is_err());
        assert!(hub.dispatch(reader, DISBAND).is_err());
        assert!(
            hub.dispatch(host, b"\x86\0\xf7\0\x05Union\0\x08Neighbor")
                .is_err()
        );
        hub.dispatch(if voluntary { reader } else { host }, REMOVE)?;
        assert_eq!(
            hub.members[&reader].mailbox.kind(ChatId(6)),
            Some(Kind::Faction)
        );
        commit(&mut hub, &db)?;
        assert_eq!(hub.members[&reader].mailbox.kind(ChatId(6)), None);
        let tag = Tag {
            text: "GRN",
            color: u32::MAX,
        };
        let expected = social::faction("Union", "Neighbor", &["Third"], Some(tag))?;
        for who in [&mut owner, &mut guest, &mut peer] {
            assert_eq!(&*who.delivery.rx.try_recv()?.body, expected);
        }
        assert_eq!(&*guest.delivery.rx.try_recv()?.body, LEAVE);
        let mut text = social::message(ChatId(6), Kind::Faction, "Reader", "hello")?;
        text[2] = 16;
        assert!(hub.dispatch(reader, &text).is_err());
        assert!(owner.delivery.rx.is_empty() && peer.delivery.rx.is_empty());
        assert_eq!(
            db.query_row(
                "SELECT position FROM faction_members WHERE member_id=9",
                [],
                |row| row.get::<_, i64>(0)
            )?,
            1
        );
        hub.dispatch(host, DISBAND)?;
        commit(&mut hub, &db)?;
        for who in [&mut owner, &mut guest, &mut peer] {
            assert_eq!(&*who.delivery.rx.try_recv()?.body, DISBAND);
        }
        assert!(guest.delivery.rx.is_empty());
        for who in [&mut owner, &mut peer] {
            assert_eq!(&*who.delivery.rx.try_recv()?.body, LEAVE);
            assert!(who.delivery.rx.is_empty());
        }
        assert!(hub.members.values().all(|p| p.mailbox.faction.is_none()));
        assert!(hub.factions.vacant() && factions::Directory::load(&db, 17)?.vacant());
    }
    Ok(())
}

/// Counts only outcomes from the failed-revision test.
static FAILED: AtomicUsize = AtomicUsize::new(0);

/// Rechecks ownership and database state after validation and rolls back a partially written transfer.
///
/// # Errors
///
/// Propagates setup, dispatch and SQL inspection errors.
///
/// # Panics
///
/// Fails on missing or duplicate outcomes, disclosure or loss of the saved tag or roster.
#[test]
fn faction_revision_failures() -> anyhow::Result<()> {
    for scenario in ["veto", "bad-edit", "departure", "rollback", "stale"] {
        let (db, mut hub) = roster_world()?;
        let events = Arc::get_mut(&mut hub.events).unwrap();
        events.observe(|outcome| {
            if matches!(outcome, Outcome::Cancelled(_) | Outcome::Rejected(_)) {
                FAILED.fetch_add(1, Ordering::Relaxed);
            }
        });
        if scenario == "veto" {
            events.before(0, |_, _| Decision::Cancel);
        }
        if scenario == "bad-edit" {
            events.before(1, |_, edit| {
                if let Edit::Text(text) = edit {
                    text.clear();
                }
                Decision::Allow
            });
        }
        let (host, mut owner) = member(&mut hub, "Neighbor", 0, 100.0)?;
        let (reader, mut guest) = member(&mut hub, "Reader", 4, 101.0)?;
        let (tx, mut rx) = mpsc::channel(1);
        hub.settle_factions(&tx, 17);
        for who in [&mut owner, &mut guest] {
            while who.delivery.rx.try_recv().is_ok() {}
        }
        if scenario == "bad-edit" {
            assert!(hub.dispatch(host, RENAME).is_err());
        } else {
            hub.dispatch(host, TRANSFER)?;
        }
        match scenario {
            "departure" => hub.leave(reader),
            "rollback" => {
                db.execute_batch("CREATE TRIGGER refused BEFORE INSERT ON faction_members BEGIN SELECT RAISE(ABORT,'busy'); END;")?;
                commit(&mut hub, &db)?;
            }
            "stale" => {
                db.execute_batch("UPDATE players SET username='Different' WHERE id=9")?;
                commit(&mut hub, &db)?;
            }
            _ => {}
        }
        hub.settle_factions(&tx, 17);
        assert_eq!(FAILED.swap(0, Ordering::Relaxed), 1);
        assert!(
            rx.try_recv().is_err() && owner.delivery.rx.is_empty() && guest.delivery.rx.is_empty()
        );
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM faction_members m JOIN faction_tags t
            ON m.owner_id=t.owner_id WHERE m.owner_id=1",
                [],
                |row| row.get::<_, i64>(0)
            )?,
            2
        );
    }
    Ok(())
}

/// Flags use an online ID for peers and cannot be spoofed through an unrelated local slot.
///
/// # Errors
///
/// Propagates setup, dispatch and delivery failures.
///
/// # Panics
///
/// Fails if a stale generation, duplicate pair or nonmember sends an update.
#[test]
fn faction_preference_scope() -> anyhow::Result<()> {
    let (_db, mut hub) = roster_world()?;
    let (reader, mut guest) = member(&mut hub, "Reader", 4, 101.0)?;
    let (other, mut observer) = member(&mut hub, "Visitor", 12, 103.0)?;
    let (tx, _) = mpsc::channel(1);
    hub.settle_factions(&tx, 17);
    for who in [&mut guest, &mut observer] {
        while who.delivery.rx.try_recv().is_ok() {}
    }
    let body = b"\x86\0\xfe\0\0\0\x01";
    assert!(hub.dispatch(other, body).is_err());
    assert!(hub.dispatch(reader, b"\x86\0\xfe\0\x01\x01\0").is_err());
    let initial = hub
        .members
        .get_mut(&reader)
        .unwrap()
        .show(reader)?
        .intro
        .unwrap();
    hub.dispatch(reader, body)?;
    hub.dispatch(reader, body)?;
    let updated = hub
        .members
        .get_mut(&reader)
        .unwrap()
        .show(reader)?
        .intro
        .unwrap();
    assert!(!Arc::ptr_eq(&initial, &updated));
    assert_eq!(&updated[updated.len() - 19..updated.len() - 17], &[0, 1]);
    let update = observer.delivery.rx.try_recv()?;
    assert_eq!(&*update.body, b"\x86\0\xfe\0\x04\0\x01");
    assert_eq!(update.subject, Some((OnlineId(4), reader)));
    assert!(observer.delivery.rx.is_empty() && guest.delivery.rx.is_empty());
    hub.leave(reader);
    assert!(hub.dispatch(reader, body).is_err());
    Ok(())
}

/// Disbanding an earlier entry cannot invalidate a concurrent rename or reveal retired groups.
///
/// # Errors
///
/// Propagates setup, routing, worker and queue failures.
///
/// # Panics
///
/// Fails when a second reservation is lost or a subsequent subscriber sees stale metadata.
#[test]
fn faction_disband_keeps_later_reservations() -> anyhow::Result<()> {
    let (db, _) = union()?;
    db.execute_batch("INSERT INTO factions VALUES(17,5,'Second','second')")?;
    let mut hub = Hub {
        factions: factions::Directory::load(&db, 17)?,
        ..Hub::default()
    };
    let (tx, mut rx) = mpsc::channel(2);
    let (host, mut owner) = member(&mut hub, "Neighbor", 0, 100.0)?;
    // Allocate channel six before the second owner arrives. Simultaneous
    // subscriptions can be visited in either order by the cursor map.
    hub.settle_factions(&tx, 17);
    assert_eq!(
        hub.members[&host].mailbox.kind(ChatId(6)),
        Some(Kind::Faction)
    );
    let (reader, mut guest) = member(&mut hub, "Reader", 4, 101.0)?;
    hub.settle_factions(&tx, 17);
    assert_eq!(
        hub.members[&reader].mailbox.kind(ChatId(7)),
        Some(Kind::Faction)
    );
    for who in [&mut owner, &mut guest] {
        while who.delivery.rx.try_recv().is_ok() {}
    }
    let rename = b"\x86\0\xfa\0\x06Second\0\x05River";
    assert!(
        hub.dispatch(host, b"\x86\0\xfa\0\x05Union\0\x06SECOND")
            .is_err()
    );
    hub.dispatch(host, DISBAND)?;
    hub.dispatch(reader, rename)?;
    hub.settle_factions(&tx, 17);
    for _ in 0..2 {
        let Work::Faction(job) = rx.try_recv()? else {
            anyhow::bail!("missing reservation");
        };
        job.run(&db);
    }
    let (_, mut late) = member(&mut hub, "Third", 8, 102.0)?;
    hub.settle_factions(&tx, 17);
    assert_eq!(&*guest.delivery.rx.try_recv()?.body, DISBAND);
    assert_eq!(&*guest.delivery.rx.try_recv()?.body, rename);
    assert_eq!(
        &*late.delivery.rx.try_recv()?.body,
        social::faction("River", "Reader", &[], None)?
    );
    assert!(late.delivery.rx.is_empty());
    assert_eq!(
        hub.members[&reader].mailbox.kind(ChatId(7)),
        Some(Kind::Faction)
    );
    Ok(())
}

/// Checks map visibility before and after the committed removal of a distant member.
///
/// # Errors
///
/// Propagates roster, mailbox, packet or commit failures.
///
/// # Panics
///
/// Fails on default disclosure, an unrelated detail, a leaked coordinate or stale access.
#[test]
fn faction_marker_scope() -> anyhow::Result<()> {
    use protocol::environment::{MapMarker, MapRequest};
    for sharing in [false, true] {
        let (db, mut hub) = roster_world()?;
        hub.marker_revisions = sharing.then(Default::default);
        let (host, mut owner) = member(&mut hub, "Neighbor", 0, 100.)?;
        let (reader, mut guest) = member(&mut hub, "Reader", 4, 900.)?;
        let (outsider, mut third) = member(&mut hub, "Visitor", 12, 101.)?;
        let (tx, _) = mpsc::channel(1);
        hub.settle_factions(&tx, 17);
        for who in [&mut owner, &mut guest, &mut third] {
            while who.delivery.rx.try_recv().is_ok() {}
        }
        let lookup = MapRequest(OnlineId(4)).encode()?;
        hub.publish_markers();
        hub.dispatch(outsider, &lookup)?;
        hub.dispatch(host, &[0x86, 0, 118, 0, 3, 0, 0, 0, 4, 0, 12])?;
        assert!(third.delivery.rx.is_empty());
        if !sharing {
            assert!(owner.delivery.rx.is_empty() && guest.delivery.rx.is_empty());
            continue;
        }
        let compact = owner.delivery.rx.try_recv()?;
        assert!(matches!(
            compact.mode,
            Mode::Sequenced {
                channel: Channel(0),
                reliable: false
            }
        ));
        let point = MapMarker::decode(&compact.body)?;
        assert_eq!(
            (point.player, point.revision, point.position),
            (OnlineId(4), 1, [900., 100.])
        );
        assert!(point.details.is_none());
        let reply = owner.delivery.rx.try_recv()?;
        let detail = MapMarker::decode(&reply.body)?;
        let names = detail.details.unwrap();
        assert_eq!(
            (names.username, names.access, names.power),
            ("Reader", "user", 0)
        );
        assert_eq!(
            (names.forename, names.surname),
            hub.members[&reader].appearance.names()?
        );
        assert!(owner.delivery.rx.is_empty());
        hub.dispatch(host, REMOVE)?;
        commit(&mut hub, &db)?;
        for who in [&mut owner, &mut guest, &mut third] {
            while who.delivery.rx.try_recv().is_ok() {}
        }
        hub.publish_markers();
        hub.dispatch(host, &lookup)?;
        hub.dispatch(reader, &MapRequest(OnlineId(0)).encode()?)?;
        assert!(owner.delivery.rx.is_empty() && guest.delivery.rx.is_empty());
    }
    Ok(())
}
