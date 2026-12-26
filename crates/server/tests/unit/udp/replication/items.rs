//! Timed equipment actions from client messages through SQLite and ordered delivery.
#[path = "items/activities.rs"]
mod activities;
#[path = "items/alarms.rs"]
mod alarm_tests;

#[path = "items/bags.rs"]
mod bags;
#[path = "items/bandages.rs"]
mod bandages;
#[path = "items/building.rs"]
mod building_tests;
#[path = "items/cargo.rs"]
mod cargo_tests;
#[path = "items/craft.rs"]
mod craft_tests;
#[path = "items/fields.rs"]
mod fields;
#[path = "items/glass.rs"]
mod glass_tests;
#[path = "items/hands.rs"]
mod hands;
#[path = "items/lights.rs"]
mod light_tests;
#[path = "items/placement.rs"]
mod placement_tests;
#[path = "items/solo.rs"]
mod solo;
#[path = "items/windows.rs"]
mod windows;

use super::super::Viewer;
use super::*;
use net::Session;
use protocol::{
    character::{self, Benefits, Definitions},
    create::CreatePlayer,
    environment::ChunkObjectStateRequest,
    raknet::{
        DataFlag, Datagram, DatagramId, Delivery, Order, OrderIndex, Record, ReliableIndex,
        ServerGuid,
    },
};
use rusqlite::Connection;
use std::net::{Ipv4Addr, SocketAddrV4};

/// Generation of the actor with server-assigned OnlineID four.
const OWNER: SessionId = SessionId(12);

/// Tile in the sanitized floor transfer capture.
const POSITION: [f32; 3] = [1200.5, 3400.25, 0.0];

/// Borrows a complete sanitized protocol fixture by literal stem.
macro_rules! fixture {
    ($stem:literal) => {
        include_bytes!(concat!(
            "../../../../../protocol/tests/fixtures/",
            $stem,
            ".bin"
        ))
        .as_slice()
    };
}

/// Creates a connected RakNet transport with the captured handshake.
///
/// # Errors
///
/// Propagates malformed addresses, transport setup or packet errors.
fn transport() -> anyhow::Result<Session> {
    let mut session = Session::new(
        ServerGuid([1; 8]),
        "192.0.2.1:16261".parse()?,
        "192.0.2.2:30000".parse()?,
        [SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0); 10],
    );
    for packet in [
        fixture!("request1"),
        fixture!("request2"),
        fixture!("request"),
    ] {
        session.receive(packet, *b"srv-time")?;
    }
    let incoming = Datagram::Data {
        flag: DataFlag::Flag84,
        sequence: DatagramId(1),
        records: vec![Record {
            delivery: Delivery::Ordered {
                reliable: ReliableIndex(1),
                order: Order {
                    channel: Channel(0),
                    index: OrderIndex(0),
                },
            },
            fragment: None,
            body: fixture!("incoming-body"),
        }],
    }
    .encode()?;
    session.receive(&incoming, *b"srv-time")?;
    session.receive_at(fixture!("ack"), Duration::from_millis(40))?;
    Ok(session)
}

/// Returns ordered channel and payload pairs emitted by `viewer` through `session`.
///
/// # Errors
///
/// Propagates delivery and framing errors.
///
/// # Panics
///
/// Fails on an unordered or fragmented equipment response.
fn drain(viewer: &mut Viewer, session: &mut Session) -> anyhow::Result<Vec<(u8, Vec<u8>)>> {
    let mut out = Vec::new();
    viewer
        .delivery
        .poll(&viewer.tracks, session, &mut out, 16)?;
    let mut replies = Vec::new();
    for datagram in out {
        let Datagram::Data { records, .. } = Datagram::decode(&datagram)? else {
            panic!("expected data")
        };
        for record in records {
            let Delivery::Ordered { order, .. } = record.delivery else {
                panic!("expected an ordered item event")
            };
            assert!(record.fragment.is_none());
            replies.push((order.channel.0, record.body.to_vec()));
        }
    }
    Ok(replies)
}

/// A server-generated starting inventory held separately by the tick and SQLite.
struct Scene {
    /// World and event handlers.
    hub: Hub,
    /// Actor's live UDP endpoint.
    viewer: Viewer,
    /// Dedicated in-memory database for the current case.
    db: Connection,
    /// Server clothing rules used to validate reloaded snapshots.
    definitions: Definitions,
    /// First worn instance allocated by the character builder.
    item: ItemId,
}

/// Drives the real inventory handlers without network I/O or timer sleeps.
impl Scene {
    /// Creates a primary character with the five garments from the editor fixture.
    ///
    /// # Errors
    ///
    /// Propagates character generation, admission or database failures.
    ///
    /// # Panics
    ///
    /// Fails if the fixture no longer supplies five initially worn items.
    fn new() -> anyhow::Result<Self> {
        let request = CreatePlayer::decode(fixture!("create-player"))?;
        let mut definitions = Definitions::default();
        definitions
            .professions
            .insert(request.profession.to_owned(), Benefits::default());
        for (index, garment) in request.worn.iter().enumerate() {
            let asset = if garment.kind == "Belt2" {
                "Belt"
            } else {
                garment.kind
            };
            definitions.clothing.insert(
                garment.kind.to_owned(),
                (
                    i16::try_from(index)?,
                    asset.to_owned(),
                    garment.location.to_owned(),
                ),
            );
        }
        let bytes = character::initial(&request, POSITION, &definitions)?;
        let inventory = Inventory::from_character(&bytes, &definitions)?;
        assert_eq!(inventory.worn_items().count(), 5);
        let item = inventory.worn_items().next().unwrap().id();
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "PRAGMA foreign_keys=ON;
             CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
             INSERT INTO players VALUES(1,'Owner');",
        )?;
        profiles::initialize(&db)?;
        db.execute(
            "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
                    VALUES(1,17,0,253,1200.5,3400.25,0,?1)",
            [bytes],
        )?;
        let (mut presence, viewer) =
            Presence::pair(OnlineId(4), "Owner", 13, inventory.appearance()?, 16);
        presence.inventory = Some((PlayerId(1), inventory));
        let mut hub = Hub::default();
        hub.enter(OWNER, POSITION, presence);
        Ok(Self {
            hub,
            viewer,
            db,
            definitions,
            item,
        })
    }

    /// Returns the authoritative inventory of the current member.
    ///
    /// # Panics
    ///
    /// Requires that the owner is still present.
    fn live(&self) -> &Inventory {
        &self.hub.members[&OWNER].inventory.as_ref().unwrap().1
    }

    /// Reloads the complete committed character through the inventory decoder.
    ///
    /// # Errors
    ///
    /// Propagates missing, malformed or incompatible saves.
    fn saved(&self) -> anyhow::Result<Inventory> {
        let bytes: Vec<u8> = self.db.query_row(
            "SELECT character FROM characters WHERE player_id=1 AND reset_id=17 AND slot=0",
            [],
            |row| row.get(0),
        )?;
        Ok(Inventory::from_character(&bytes, &self.definitions)?)
    }

    /// Substitutes the generated instance into the captured unequip request.
    ///
    /// # Panics
    ///
    /// Requires a complete 94-byte action fixture.
    fn unequip(&self) -> Vec<u8> {
        let mut body = fixture!("equipment/unequip").to_vec();
        body[57..61].copy_from_slice(&self.item.0.to_be_bytes());
        body
    }

    /// Requests a transfer of `item` from the primary inventory to `square`.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable destinations or instance IDs.
    fn transfer(item: ItemId, square: [i32; 3]) -> anyhow::Result<Vec<u8>> {
        Ok(Packet::Transfer {
            action: ActionId(7),
            phase: Phase::Request,
            actor: Actor::Primary,
            item,
            from: Container::Inventory(Actor::Primary),
            to: Container::Floor(square),
        }
        .encode()?)
    }

    /// Expires the current deadline and submits its worker job to `jobs`.
    ///
    /// # Panics
    ///
    /// Requires a pending action for the owner.
    fn expire(&mut self, jobs: &mpsc::Sender<Work>) {
        self.hub.items.pending.get_mut(&OWNER).unwrap().deadline = Instant::now();
        self.hub.settle(jobs, 17, Duration::from_secs(3));
    }

    /// Processes one due job and confirms that publication follows its commit.
    ///
    /// # Errors
    ///
    /// Propagates missing jobs, incompatible inventory snapshots or storage errors.
    ///
    /// # Panics
    ///
    /// Fails on premature publication, duplicate work or a divergent final inventory.
    fn commit(&mut self) -> anyhow::Result<()> {
        let before = self.live().to_character()?;
        let (jobs, mut rx) = mpsc::channel(1);
        self.expire(&jobs);
        let Work::Inventory(job) = rx.try_recv()? else {
            panic!("expected inventory work")
        };
        assert_eq!(self.saved()?.to_character()?, before);
        job.run(&mut self.db);
        assert_eq!(self.live().to_character()?, before);
        self.hub.settle(&jobs, 17, Duration::from_secs(3));
        assert!(self.hub.items.pending.is_empty() && rx.is_empty());
        assert_eq!(self.live().to_character()?, self.saved()?.to_character()?);
        Ok(())
    }
}

/// Checks that a duration policy changes the timed response and only valid proposals start.
///
/// # Errors
///
/// Propagates fixture, database, delivery and transport errors.
///
/// # Panics
///
/// Fails if vetoed or fractional durations lead to a reply or an inventory change.
#[test]
fn timed_action_policy() -> anyhow::Result<()> {
    use crate::events::Decision;
    let mut scene = Scene::new()?;
    let mut session = transport()?;
    let request = scene.unequip();
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(5, |event, edit| {
            assert!(matches!(
                event.action,
                Action::Unequip {
                    reference: ActionId(8),
                    ..
                }
            ));
            let Edit::Duration(duration) = edit else {
                panic!("missing duration")
            };
            **duration = Duration::from_millis(250);
            Decision::Allow
        });
    scene.hub.dispatch(OWNER, &request)?;
    let replies = drain(&mut scene.viewer, &mut session)?;
    assert_eq!(replies.len(), 1);
    assert!(matches!(
        Packet::decode(&replies[0].1, Source::Server)?,
        Packet::TimedResult {
            duration: Some(250),
            ..
        }
    ));
    scene.hub.cancel_item(OWNER, None);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(10, |_, edit| {
            if let Edit::Duration(duration) = edit {
                **duration += Duration::from_nanos(1);
            }
            Decision::Allow
        });
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(-10, |_, _| Decision::Cancel);
    scene.hub.dispatch(OWNER, &request)?;
    assert_eq!(
        drain(&mut scene.viewer, &mut session)?,
        [(1, reject_action(ActionId(8), OnlineId(4))?.to_vec())]
    );
    assert!(scene.hub.items.pending.is_empty());
    assert!(scene.live().worn(scene.item) && scene.saved()?.worn(scene.item));
    Ok(())
}

/// Verifies the two commits, ordered owner replies and visibility after a restart.
///
/// # Errors
///
/// Propagates rejected messages, missing jobs or invalid durable snapshots.
///
/// # Panics
///
/// Fails on item loss, a stale visual, premature delivery or duplicate floor publication.
#[test]
fn unequip_drop_and_restore() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let item = scene.item;
    let record = scene.live().get(item).unwrap().record().to_owned();
    let mut session = transport()?;
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    let notices = drain(&mut scene.viewer, &mut session)?;
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].0, 1);
    assert!(matches!(
        Packet::decode(&notices[0].1, Source::Server)?,
        Packet::TimedResult {
            action: ActionId(8),
            player: OnlineId(4),
            duration: Some(1000)
        }
    ));
    assert!(scene.live().worn(item));
    scene.commit()?;
    let saved = scene.saved()?;
    assert_eq!(saved.items().len(), 5);
    assert_eq!(saved.worn_items().count(), 4);
    assert!(!saved.worn(item));
    let notices = drain(&mut scene.viewer, &mut session)?;
    assert_eq!(notices.len(), 4);
    assert_eq!(notices[0], (0, saved.sync(OnlineId(4))?));
    assert_eq!(notices[1], (0, saved.sync_visuals(OnlineId(4))?));
    assert_eq!(notices[2], (0, saved.sync_hands(OnlineId(4))?));
    assert_eq!(notices[3].0, 1);
    assert!(matches!(
        Packet::decode(&notices[3].1, Source::Server)?,
        Packet::TimedResult {
            action: ActionId(8),
            player: OnlineId(4),
            duration: None
        }
    ));

    scene
        .hub
        .dispatch(OWNER, &Scene::transfer(item, [1200, 3400, 0])?)?;
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    scene.commit()?;
    assert!(scene.saved()?.get(item).is_none());
    let drops = profiles::floor_drops(&scene.db, 17)?;
    assert_eq!(drops.len(), 1);
    assert_eq!(drops[0].record, record);
    let world = drops[0].body.clone();
    let notices = drain(&mut scene.viewer, &mut session)?;
    assert_eq!(
        notices
            .iter()
            .map(|(channel, body)| (*channel, body[2]))
            .collect::<Vec<_>>(),
        [(1, 120), (1, 126), (1, 129), (1, 120)]
    );
    assert!(matches!(Packet::decode(&notices[0].1, Source::Server)?,
        Packet::Transfer { phase: Phase::Accepted(10), item: id, .. } if id == item));
    assert!(matches!(Packet::decode(&notices[1].1, Source::Server)?,
        Packet::Remove { item: id, target: Container::Inventory(Actor::Online(OnlineId(4))) } if id == item));
    assert_eq!(notices[2].1, world);
    assert!(matches!(Packet::decode(&notices[3].1, Source::Server)?,
        Packet::Transfer { phase: Phase::Done(10), item: id, .. } if id == item));
    let request = ChunkObjectStateRequest {
        chunks: vec![[150, 425], [150, 425]],
    }
    .encode()?;
    let (jobs, _receiver) = mpsc::channel(1);
    scene.hub.dispatch(OWNER, &request)?;
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(drain(&mut scene.viewer, &mut session)?.is_empty());

    let mut restarted = Hub::default();
    restarted.restore(profiles::restore_inventory(
        &scene.db,
        17,
        &scene.definitions,
    )?);
    let (member, mut viewer) = Presence::pair(OnlineId(8), "Nearby", 13, saved.appearance()?, 16);
    restarted.enter(SessionId(20), POSITION, member);
    let (member, mut far) = Presence::pair(OnlineId(12), "Far", 13, saved.appearance()?, 16);
    restarted.enter(SessionId(21), [10.5, 10.5, 0.0], member);
    for id in [SessionId(20), SessionId(21), SessionId(20)] {
        restarted.dispatch(id, &request)?;
    }
    restarted.settle(&jobs, 17, Duration::ZERO);
    assert_eq!(drain(&mut viewer, &mut transport()?)?, [(1, world)]);
    assert!(drain(&mut far, &mut transport()?)?.is_empty());
    Ok(())
}

/// Rejects forged actors, unavailable items and transfers outside the current square range.
///
/// # Errors
///
/// Propagates valid setup, cancellation and ownership transitions.
///
/// # Panics
///
/// Fails if a stale cancellation stops another action or rejected input changes storage.
#[test]
fn cancellation_and_ownership() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let before = scene.saved()?.to_character()?;
    let mut wrong = scene.unequip();
    wrong[43..45].copy_from_slice(&0_i16.to_be_bytes());
    assert!(scene.hub.dispatch(OWNER, &wrong).is_err());
    let mut other = scene.unequip();
    other[57..61].copy_from_slice(&i32::MAX.to_be_bytes());
    assert!(scene.hub.dispatch(OWNER, &other).is_err());
    assert!(
        scene
            .hub
            .dispatch(OWNER, &Scene::transfer(scene.item, [1200, 3400, 0])?)
            .is_err()
    );
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(7)).encode()?)?;
    assert!(scene.hub.items.pending.contains_key(&OWNER));
    scene
        .hub
        .dispatch(OWNER, fixture!("equipment/unequip-cancel"))?;
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(scene.saved()?.to_character()?, before);
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    scene.commit()?;
    for (item, square) in [
        (ItemId(i32::MAX), [1200, 3400, 0]),
        (scene.item, [1202, 3400, 0]),
        (scene.item, [1200, 3400, 1]),
    ] {
        assert!(
            scene
                .hub
                .dispatch(OWNER, &Scene::transfer(item, square)?)
                .is_err()
        );
    }
    scene
        .hub
        .dispatch(OWNER, &Scene::transfer(scene.item, [1200, 3400, 0])?)?;
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] += 5.0;
    let (jobs, mut rx) = mpsc::channel(1);
    scene.expire(&jobs);
    assert!(rx.try_recv().is_err());
    assert!(scene.hub.items.pending.is_empty());
    assert!(scene.saved()?.get(scene.item).is_some());
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    Ok(())
}

/// A stale timed cancellation cannot stop the independent transaction counter.
///
/// # Errors
///
/// Propagates fixture setup, dispatch or worker failures.
///
/// # Panics
///
/// Fails if a transfer with the same byte reference loses its reservation.
#[test]
fn cancellation_is_scoped_to_timed_actions() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    scene.commit()?;
    scene
        .hub
        .dispatch(OWNER, &Scene::transfer(scene.item, [1200, 3400, 0])?)?;
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(7)).encode()?)?;
    assert!(scene.hub.items.pending.contains_key(&OWNER));
    scene.commit()?;
    assert!(scene.saved()?.get(scene.item).is_none());
    Ok(())
}

/// Forged layer changes receive private corrections without changing durable items.
///
/// # Errors
///
/// Propagates setup, validation, transport and save decoding errors.
///
/// # Panics
///
/// Fails on an unauthorized mutation, observer broadcast, policy call or excess reply.
#[test]
fn private_layer_corrections() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let mut peer = second(&mut scene, SessionId(13))?;
    let before = scene.saved()?.to_character()?;
    let mut wire = transport()?;
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |_, _| panic!("report invoked policy"));
    let mut clothing = scene.live().sync_clothing(OnlineId(0))?;
    let mut surfaces = scene.live().sync_visuals(OnlineId(0))?;
    scene.hub.dispatch(OWNER, &clothing)?;
    scene.hub.dispatch(OWNER, &surfaces)?;
    assert!(drain(&mut scene.viewer, &mut wire)?.is_empty());
    clothing[6..10].copy_from_slice(&i32::MAX.to_be_bytes());
    surfaces[6 + 226..6 + 230].copy_from_slice(&i32::MAX.to_be_bytes());
    for report in [&clothing, &surfaces] {
        scene.hub.dispatch(OWNER, report)?;
        assert_eq!(
            drain(&mut scene.viewer, &mut wire)?,
            [
                (0, scene.live().sync_clothing(OnlineId(4))?),
                (0, scene.live().sync_visuals(OnlineId(4))?),
            ]
        );
    }
    assert!(scene.hub.dispatch(OWNER, &clothing).is_err());
    assert!(drain(&mut peer, &mut transport()?)?.is_empty());
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(scene.live().to_character()?, before);
    assert_eq!(scene.saved()?.to_character()?, before);
    Ok(())
}

/// A pending action takes precedence over a stale client projection.
///
/// # Errors
///
/// Propagates setup, transfer and delivery errors.
///
/// # Panics
///
/// Fails on a second reply or a premature change to the authoritative inventory.
#[test]
fn suppress_pending_correction() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    scene.hub.dispatch(OWNER, &[0x86, 0, 17, 0, 0, 0])?;
    assert_eq!(drain(&mut scene.viewer, &mut transport()?)?.len(), 1);
    assert!(scene.live().worn(scene.item));
    assert!(scene.saved()?.worn(scene.item));
    Ok(())
}

/// A structurally valid action on an unowned item gets a private refusal.
///
/// # Errors
///
/// Propagates fixture, database and delivery errors.
///
/// # Panics
///
/// Fails if dispatch stalls the client, reflects a partial request or disturbs active work.
#[test]
fn declined_timed_request() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let mut request = scene.unequip();
    request[57..61].copy_from_slice(&123456789_i32.to_be_bytes());
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    scene.hub.decline_request(OWNER, &request);
    let mut session = transport()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut session)?,
        [(1, reject_action(ActionId(8), OnlineId(4))?.to_vec())]
    );
    assert!(scene.hub.items.pending.is_empty());
    scene
        .hub
        .decline_request(OWNER, &request[..request.len() - 1]);
    scene.hub.decline_request(SessionId(999), &request);
    let wait = fixture!("equipment/wait-standing");
    assert!(matches!(
        Packet::decode(wait, Source::Client)?,
        Packet::TimedRequest {
            kind: "ISWaitWhileGettingUp",
            ..
        }
    ));
    scene.hub.decline_request(OWNER, wait);
    assert!(drain(&mut scene.viewer, &mut session)?.is_empty());
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    scene.hub.decline_request(OWNER, &request);
    let replies = drain(&mut scene.viewer, &mut session)?;
    assert_eq!(replies.len(), 1);
    assert!(matches!(
        Packet::decode(&replies[0].1, Source::Server)?,
        Packet::TimedResult {
            duration: Some(_),
            ..
        }
    ));
    assert!(scene.saved()?.worn(scene.item));
    Ok(())
}

/// Replaying a vetoed transfer must not buy another policy decision.
///
/// # Errors
///
/// Propagates setup, initial refusal and save errors.
///
/// # Panics
///
/// Fails on a repeat decision, an accepted replay or a changed ground claim.
#[test]
fn vetoed_transfer_replay() -> anyhow::Result<()> {
    let mut scene = dropped()?;
    let request = pickup(scene.item);
    let events = Arc::get_mut(&mut scene.hub.events).unwrap();
    events.before(0, |_, _| crate::events::Decision::Cancel);
    scene.hub.dispatch(OWNER, &request)?;
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    scene.hub.decline_request(OWNER, &request);
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, reject_transfer(ActionId(8))?.to_vec())]
    );
    assert!(scene.hub.items.pending.is_empty());
    assert!(scene.saved()?.get(scene.item).is_none());
    Ok(())
}

/// A timed veto cannot be retried under a changed payload or reused in another action.
///
/// # Errors
///
/// Propagates setup, the first veto, transport and save decoding errors.
///
/// # Panics
///
/// Fails on a second decision, extra refusal, staged action or durable mutation.
#[test]
fn vetoed_timed_replay() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let before = scene.saved()?.to_character()?;
    let mut request = scene.unequip();
    let events = Arc::get_mut(&mut scene.hub.events).unwrap();
    events.before(0, |_, _| crate::events::Decision::Cancel);
    scene.hub.dispatch(OWNER, &request)?;
    let other = scene.live().items()[1].id();
    request[57..61].copy_from_slice(&other.0.to_be_bytes());
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, reject_action(ActionId(8), OnlineId(4))?.to_vec())]
    );
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(scene.saved()?.to_character()?, before);
    Ok(())
}

/// Creates a new independent profile for the second player in `scene`.
///
/// Returns the viewer for generation `peer` with online ID eight.
///
/// # Errors
///
/// Propagates creation, database and appearance validation failures.
///
/// # Panics
///
/// Requires the original character fixture to include at least two garments.
fn second(scene: &mut Scene, peer: SessionId) -> anyhow::Result<Viewer> {
    let request = CreatePlayer::decode(fixture!("create-player"))?;
    let bytes = character::initial(&request, POSITION, &scene.definitions)?;
    let mut inventory = Inventory::from_character(&bytes, &scene.definitions)?;
    let first = inventory.worn_items().next().unwrap().id();
    inventory.set_worn(first, false)?;
    scene
        .db
        .execute("INSERT INTO players VALUES(2,'Peer')", [])?;
    scene.db.execute(
        "INSERT INTO characters(player_id,reset_id,slot,version,x,y,z,character)
           VALUES(2,17,0,253,1200.5,3400.25,0,?1)",
        [inventory.to_character()?],
    )?;
    let (mut presence, viewer) =
        Presence::pair(OnlineId(8), "Peer", 13, inventory.appearance()?, 16);
    presence.inventory = Some((PlayerId(2), inventory));
    scene.hub.enter(peer, POSITION, presence);
    Ok(viewer)
}

/// Rebinds the captured floor pickup to `item` on the test square.
///
/// # Panics
///
/// Requires the 33-byte reference request.
fn pickup(item: ItemId) -> Vec<u8> {
    let mut body = fixture!("equipment/pickup").to_vec();
    body[25..29].copy_from_slice(&item.0.to_be_bytes());
    body
}

/// Rebinds the captured wear action to `item` and authenticated `player`.
///
/// # Panics
///
/// Requires the 60-byte reference request.
fn wear(player: OnlineId, item: ItemId) -> Vec<u8> {
    let mut body = fixture!("equipment/wear").to_vec();
    body[42..44].copy_from_slice(&player.0.to_be_bytes());
    body[56..60].copy_from_slice(&item.0.to_be_bytes());
    body
}

/// Submits the proposal for `actor` to an isolated worker and applies its result.
///
/// # Errors
///
/// Propagates missing jobs or invalid fixture state.
///
/// # Panics
///
/// Requires one active proposal and no other work due in `scene`.
fn complete(scene: &mut Scene, actor: SessionId) -> anyhow::Result<()> {
    let (jobs, mut rx) = mpsc::channel(1);
    scene.hub.items.pending.get_mut(&actor).unwrap().deadline = Instant::now();
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    let Work::Inventory(job) = rx.try_recv()? else {
        panic!("expected inventory job")
    };
    job.run(&mut scene.db);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(!scene.hub.items.pending.contains_key(&actor));
    Ok(())
}

thread_local! {
    /// Started and terminal notifications for the current inventory scenario.
    static TIMELINE: std::cell::RefCell<Vec<Notice>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Exercises the same reference on two generations, racing for one garment.
///
/// # Errors
///
/// Propagates fixture, transaction and delivery failures.
///
/// # Panics
///
/// Fails on duplicate policy dispatch, premature movement, stale indices,
/// inventory disclosure or divergent ownership after a fresh startup scan.
#[test]
fn contested_pickup_wear_and_reopen() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    let peer = SessionId(31);
    let mut viewer = second(&mut scene, peer)?;
    let item = scene.item;
    let original = scene.live().get(item).unwrap().record().to_vec();
    for (receiver, id) in [(&mut scene.viewer, OnlineId(8)), (&mut viewer, OnlineId(4))] {
        let now = Instant::now();
        receiver.refresh(now)?;
        let intro = receiver
            .tracks
            .get_mut(&id)
            .unwrap()
            .next(id, now)?
            .unwrap();
        assert_eq!(intro.0[2], 7);
    }
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    scene.commit()?;
    scene
        .hub
        .dispatch(OWNER, &Scene::transfer(item, [1200, 3400, 0])?)?;
    scene.commit()?;
    let mut owner_wire = transport()?;
    let mut peer_wire = transport()?;
    drain(&mut scene.viewer, &mut owner_wire)?;
    let delivered = drain(&mut viewer, &mut peer_wire)?;
    assert_eq!(
        delivered
            .iter()
            .map(|(channel, body)| (*channel, body[2]))
            .collect::<Vec<_>>(),
        [(0, 17), (0, 18), (1, 129)]
    );
    assert_eq!(delivered[0].1, scene.live().sync(OnlineId(4))?);
    let request = pickup(item);
    TIMELINE.with_borrow_mut(Vec::clear);
    let events = Arc::get_mut(&mut scene.hub.events).unwrap();
    events.observe(|n| TIMELINE.with_borrow_mut(|v| v.push(n)));
    events.before(5, |event, edit| {
        if let (Action::Pickup { .. }, Edit::Duration(duration)) = (event.action, edit) {
            **duration = Duration::from_millis(300);
        }
        crate::events::Decision::Allow
    });
    let mut wrong = request.clone();
    wrong[23] ^= 1;
    assert!(scene.hub.dispatch(peer, &wrong).is_err());
    scene.hub.members.get_mut(&peer).unwrap().position[0] += 3.0;
    assert!(scene.hub.dispatch(peer, &request).is_err());
    scene.hub.members.get_mut(&peer).unwrap().position = POSITION;
    scene.hub.dispatch(peer, &request)?;
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    assert!(scene.hub.dispatch(peer, &request).is_err());
    assert_eq!(profiles::floor_drops(&scene.db, 17)?.len(), 1);
    complete(&mut scene, peer)?;
    assert!(scene.hub.dispatch(OWNER, &request).is_err());
    assert!(scene.hub.dispatch(peer, &request).is_err());
    let replies = drain(&mut viewer, &mut peer_wire)?;
    assert_eq!(
        replies
            .iter()
            .map(|(channel, body)| (*channel, body[2]))
            .collect::<Vec<_>>(),
        [(1, 120), (1, 132), (1, 125), (1, 120)]
    );
    assert_eq!(
        replies[0].1,
        Pickup::decode(&request)?.reply(OnlineId(8), Phase::Accepted(300))?
    );
    assert_eq!(
        replies[3].1,
        Pickup::decode(&request)?.reply(OnlineId(8), Phase::Done(300))?
    );
    assert_eq!(
        drain(&mut scene.viewer, &mut owner_wire)?,
        [replies[1].clone()]
    );
    TIMELINE.with_borrow(|v| {
        assert!(
            matches!(v.as_slice(), [Notice::Started(e,d), Notice::Applied(a)]
            if e == a && e.session==peer && *d==Duration::from_millis(300))
        );
    });
    let dress = wear(OnlineId(8), item);
    assert!(scene.hub.dispatch(OWNER, &dress).is_err());
    scene.hub.dispatch(peer, &dress)?;
    complete(&mut scene, peer)?;
    let replies = drain(&mut viewer, &mut peer_wire)?;
    assert_eq!(
        replies
            .iter()
            .map(|(channel, body)| (*channel, body[2]))
            .collect::<Vec<_>>(),
        [(1, 122), (0, 17), (0, 18), (1, 122)]
    );
    TIMELINE.with_borrow(|v| {
        assert!(matches!(&v[2..], [Notice::Started(e,_), Notice::Applied(a)]
            if e == a && matches!(a.action, Action::Wear { item: i, .. } if i == item)));
    });
    assert!(scene.hub.items.chunks.is_empty());
    assert!(scene.hub.items.viewers.is_empty());
    assert!(profiles::restore_inventory(&scene.db, 17, &scene.definitions)?.is_empty());
    assert!(scene.saved()?.get(item).is_none());
    let held: Vec<u8> = scene.db.query_row(
        "SELECT character FROM characters WHERE player_id=2",
        [],
        |row| row.get(0),
    )?;
    let inventory = Inventory::from_character(&held, &scene.definitions)?;
    assert!(inventory.worn(item));
    assert_eq!(inventory.get(item).unwrap().record(), original);
    assert_eq!(replies[1].1, inventory.sync(OnlineId(8))?);
    assert_eq!(replies[2].1, inventory.sync_visuals(OnlineId(8))?);
    assert_eq!(
        drain(&mut scene.viewer, &mut owner_wire)?,
        [replies[1].clone(), replies[2].clone()]
    );
    Ok(())
}

/// Verifies initial floor visibility even if all chunk requests preceded publication.
///
/// # Errors
///
/// Propagates fixture, database, delivery or transport errors.
///
/// # Panics
///
/// Fails on an absent placement or duplicate replay after a later request.
#[test]
fn restored_floor_without_a_post_join_request() -> anyhow::Result<()> {
    let mut scene = dropped()?;
    let drop = profiles::floor_drops(&scene.db, 17)?.remove(0);
    let peer = SessionId(99);
    let mut viewer = second(&mut scene, peer)?;
    let (jobs, _rx) = mpsc::channel(1);
    let mut wire = transport()?;
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert_eq!(drain(&mut viewer, &mut wire)?, [(1, drop.body)]);
    scene.hub.floor_for(peer, &[[150, 425]]);
    scene.hub.settle(&jobs, 17, Duration::ZERO);
    assert!(drain(&mut viewer, &mut wire)?.is_empty());
    Ok(())
}

/// Returns a scene whose first garment has reached the floor after two commits.
///
/// # Errors
///
/// Propagates fixture, write, transport and dispatch errors.
///
/// # Panics
///
/// Requires the reference character and ordered responses to be consistent.
fn dropped() -> anyhow::Result<Scene> {
    let mut scene = Scene::new()?;
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    scene.commit()?;
    scene
        .hub
        .dispatch(OWNER, &Scene::transfer(scene.item, [1200, 3400, 0])?)?;
    scene.commit()?;
    drain(&mut scene.viewer, &mut transport()?)?;
    Ok(scene)
}

/// Veto, invalid duration and departure leave the same object available.
///
/// # Errors
///
/// Propagates storage, transport or dispatch failures.
///
/// # Panics
///
/// Fails on any premature change, stale request or additional observation.
#[test]
fn pickup_policy_and_departure() -> anyhow::Result<()> {
    use crate::events::Decision;
    let mut scene = dropped()?;
    let request = pickup(scene.item);
    TIMELINE.with_borrow_mut(Vec::clear);
    let events = Arc::get_mut(&mut scene.hub.events).unwrap();
    events.observe(|n| TIMELINE.with_borrow_mut(|v| v.push(n)));
    events.before(0, |event, edit| {
        let Action::Pickup { reference, .. } = event.action else {
            panic!("unexpected policy")
        };
        if reference == ActionId(8) {
            return Decision::Cancel;
        }
        if reference == ActionId(9)
            && let Edit::Duration(duration) = edit
        {
            **duration = Duration::from_secs(31);
        }
        Decision::Allow
    });
    scene.hub.dispatch(OWNER, &request)?;
    let mut retry = request.clone();
    retry[3] = 9;
    assert!(scene.hub.dispatch(OWNER, &retry).is_err());
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, reject_transfer(ActionId(8))?.to_vec())]
    );
    retry[3] = 10;
    scene.hub.dispatch(OWNER, &retry)?;
    scene.hub.leave(OWNER);
    assert!(scene.hub.dispatch(OWNER, &retry).is_err());
    assert!(scene.hub.items.pending.is_empty());
    assert!(scene.hub.items.viewers[&scene.item].is_empty());
    assert!(scene.saved()?.get(scene.item).is_none());
    assert_eq!(profiles::floor_drops(&scene.db, 17)?.len(), 1);
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(), [
        Notice::Cancelled(_), Notice::Rejected(_), Notice::Started(start,_),
        Notice::Cancelled(end), Notice::Left(OWNER)
    ] if start == end))
    });
    Ok(())
}

/// A submitted claim can commit after departure and still has one final outcome.
///
/// # Errors
///
/// Propagates setup, worker and inventory decoding failures.
///
/// # Panics
///
/// Fails on a missing transaction, a second copy, or an unobserved commit.
#[tokio::test]
async fn submitted_pickup_survives_shutdown() -> anyhow::Result<()> {
    let mut scene = dropped()?;
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|n| TIMELINE.with_borrow_mut(|v| v.push(n)));
    scene.hub.dispatch(OWNER, &pickup(scene.item))?;
    let (jobs, mut rx) = mpsc::channel(1);
    scene.expire(&jobs);
    scene.hub.leave(OWNER);
    let Work::Inventory(job) = rx.try_recv()? else {
        panic!("missing claim")
    };
    job.run(&mut scene.db);
    scene.hub.drain_items().await;
    assert!(scene.hub.items.viewers.is_empty() && scene.hub.items.chunks.is_empty());
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    assert!(scene.saved()?.get(scene.item).is_some());
    TIMELINE.with_borrow(|v| {
        assert!(matches!(v.as_slice(), [
        Notice::Started(start,_), Notice::Left(OWNER), Notice::Applied(end)
    ] if start == end))
    });
    Ok(())
}

/// A removed object must not reappear after a new drop reuses its square.
///
/// # Errors
///
/// Propagates unexpected dispatch or storage errors.
///
/// # Panics
///
/// Fails if an earlier transfer can reclaim the item or replace its reservation.
#[test]
fn replay_after_redrop_and_reference_wrap() -> anyhow::Result<()> {
    let mut scene = dropped()?;
    let item = scene.item;
    let old = pickup(item);
    scene.hub.dispatch(OWNER, &old)?;
    scene.commit()?;
    let mut drop = Scene::transfer(item, [1200, 3400, 0])?;
    drop[3] = 9;
    scene.hub.dispatch(OWNER, &drop)?;
    scene.commit()?;
    assert!(scene.hub.dispatch(OWNER, &old).is_err());
    assert!(scene.hub.items.pending.is_empty());
    let mut next = old.clone();
    scene.hub.members.get_mut(&OWNER).unwrap().completed[1] = Some(ActionId(255));
    next[3] = 0;
    assert!(scene.hub.dispatch(OWNER, &next).is_err());
    next[3] = 1;
    scene.hub.dispatch(OWNER, &next)?;
    scene.commit()?;
    assert!(scene.saved()?.get(item).is_some());
    Ok(())
}

/// A failed wear write rejects the accepted request without publishing clothing.
///
/// # Errors
///
/// Propagates setup, transport or snapshot errors.
///
/// # Panics
///
/// Fails on a false success, forced reload, or a mutated live or durable slot.
#[test]
fn wear_rollback_rejects_without_clothing() -> anyhow::Result<()> {
    let mut scene = Scene::new()?;
    scene.hub.dispatch(OWNER, &scene.unequip())?;
    scene.commit()?;
    let mut wire = transport()?;
    drain(&mut scene.viewer, &mut wire)?;
    scene.db.execute_batch(
        "CREATE TRIGGER reject_wear BEFORE UPDATE ON characters
                            BEGIN SELECT RAISE(ABORT,'write failure'); END;",
    )?;
    scene.hub.dispatch(OWNER, &wear(OnlineId(4), scene.item))?;
    complete(&mut scene, OWNER)?;
    let replies = drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[1], (1, fixture!("equipment/rejected").to_vec()));
    assert!(!scene.live().worn(scene.item) && !scene.saved()?.worn(scene.item));
    assert!(scene.hub.members[&OWNER].changes.is_some());
    Ok(())
}

/// A wall away from storage blocks walking, floor transfers and stale queued access.
///
/// # Errors
///
/// Propagates fixture, transaction, transport and correction decoding errors.
///
/// # Panics
///
/// Fails on an unauthorized action, an incorrect private correction or a missed clear path.
#[test]
fn wall_blocks_motion_and_transfer() -> anyhow::Result<()> {
    use protocol::environment::Teleport;
    let mut scene = Scene::new()?;
    scene.hub.windows.mapped = true;
    let start = [10768.5, 10264.5, 0.];
    let across = [10768.5, 10263.5, 0.];
    let clear = [10768.5, 10265.5, 0.];
    scene.hub.members.get_mut(&OWNER).unwrap().position = start;
    assert!(world::geometry::reachable(start, [10768, 10263, 0]));
    assert!(scene.hub.clear_step(OWNER, start, clear));
    for _ in 0..4 {
        assert!(!scene.hub.clear_step(OWNER, start, across));
    }
    let mut out = Vec::new();
    let mut network = transport()?;
    let viewer = &mut scene.viewer;
    assert_eq!(
        viewer
            .delivery
            .poll(&viewer.tracks, &mut network, &mut out, 8)?,
        1
    );
    let Datagram::Data { records, .. } = Datagram::decode(&out[0])? else {
        panic!()
    };
    assert_eq!(records.len(), 1);
    assert!(matches!(records[0].delivery, Delivery::Reliable(_)));
    assert_eq!(
        Teleport::decode(records[0].body)?,
        Teleport {
            player: OnlineId(4),
            position: start
        }
    );
    assert_eq!(scene.hub.members[&OWNER].position, start);
    scene.hub.item_action(OWNER, &scene.unequip())?;
    scene.commit()?;
    let blocked = Scene::transfer(scene.item, [10768, 10263, 0])?;
    assert!(scene.hub.item_action(OWNER, &blocked).is_err());
    assert!(scene.hub.items.pending.is_empty());
    let permitted = Scene::transfer(scene.item, [10768, 10264, 0])?;
    scene.hub.members.get_mut(&OWNER).unwrap().position = clear;
    scene.hub.item_action(OWNER, &permitted)?;
    scene.hub.members.get_mut(&OWNER).unwrap().position = across;
    let (tx, rx) = mpsc::channel(1);
    scene.expire(&tx);
    assert!(rx.is_empty() && scene.hub.items.pending.is_empty());
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    assert!(scene.saved()?.get(scene.item).is_some());
    Ok(())
}
