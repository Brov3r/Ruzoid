//! Timed equipment actions from client messages through SQLite and ordered delivery.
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
    assert!(drain(&mut scene.viewer, &mut session)?.is_empty());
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
    assert_eq!(notices.len(), 2);
    assert_eq!(notices[0], (0, saved.sync(OnlineId(4))?));
    assert_eq!(notices[1].0, 1);
    assert!(matches!(
        Packet::decode(&notices[1].1, Source::Server)?,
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
    restarted.restore(drops);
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
