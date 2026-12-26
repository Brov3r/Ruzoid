//! Timed carried-container moves through policy, the tick and SQLite.
//!
//! The primary character comes from the sanitized editor request. All bag
//! identities and transaction requests here are synthetic server scenarios.

use super::*;
use crate::events::Decision;
use Location::{Bag, Floor, Inventory as Root};

#[path = "ground.rs"]
mod ground;

#[path = "stationary.rs"]
mod stations;

/// First issued schoolbag, initially empty.
const FIRST: ItemId = ItemId(701);
/// Second issued schoolbag, also used as a nested destination.
const SECOND: ItemId = ItemId(702);
/// Independent bag used for direct moves and capacity checks.
const THIRD: ItemId = ItemId(703);
/// Loaded square at the owner's initial position.
const TILE: Square = Square {
    x: 1200,
    y: 3400,
    z: 0,
};
/// Owner's network identity after authentication.
const ONLINE: OnlineId = OnlineId(4);

/// Creates an owner with three bags and an unworn belt in memory and on disk.
///
/// # Errors
///
/// Propagates fixture, appearance, inventory or database failures.
///
/// # Panics
///
/// Fails on an absent owner, divergent save, unexpected floor item or shared policy registry.
fn issued() -> anyhow::Result<Scene> {
    let mut scene = Scene::new()?;
    scene.definitions.clothing.insert(
        "Bag_Schoolbag".into(),
        (43, "Bag_SchoolBag".into(), "base:back".into()),
    );
    let mut inventory = scene.live().clone();
    inventory.set_worn(scene.item, false)?;
    for id in [FIRST, SECOND, THIRD] {
        inventory.insert(Clothing::schoolbag(id, &scene.definitions)?)?;
    }
    let member = scene.hub.members.get_mut(&OWNER).unwrap();
    member.appearance = inventory.appearance()?;
    scene.db.execute(
        "UPDATE characters SET character=?1 WHERE player_id=1 AND reset_id=17 AND slot=0",
        [inventory.to_character()?],
    )?;
    member.inventory = Some((PlayerId(1), inventory));
    assert_eq!(scene.saved()?.to_character()?, scene.live().to_character()?);
    assert!(profiles::restore_inventory(&scene.db, 17, &scene.definitions)?.is_empty());
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .observe(|n| TIMELINE.with_borrow_mut(|v| v.push(n)));
    Ok(scene)
}

/// A direct drag from a worn slot releases the layer in the same commit.
///
/// # Errors
///
/// Propagates fixture, transaction or delivery errors.
///
/// # Panics
///
/// Fails on a missing layer, premature release, double decision or lost item.
#[test]
fn worn_to_bag_is_one_action() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let item = scene.live().worn_items().next().unwrap().id();
    let mut wire = transport()?;
    let body = request(1, item, Root, Bag(FIRST));
    scene.hub.dispatch(OWNER, &body)?;
    assert!(scene.live().worn(item) && scene.saved()?.worn(item));
    scene.commit()?;
    let saved = scene.saved()?;
    assert!(!saved.worn(item) && saved.get(item).is_none());
    assert!(saved.in_bag(FIRST, item).is_some());
    assert_eq!(saved.ids().filter(|id| *id == item).count(), 1);
    let replies = drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(
        replies
            .iter()
            .map(|(channel, b)| (*channel, b[2]))
            .collect::<Vec<_>>(),
        [
            (1, 120),
            (0, 17),
            (0, 18),
            (0, 19),
            (1, 126),
            (1, 125),
            (1, 120)
        ]
    );
    assert_eq!(replies[1].1, saved.sync_clothing(ONLINE)?);
    assert_eq!(replies[2].1, saved.sync_visuals(ONLINE)?);
    assert_eq!(replies[3].1, saved.sync_hands(ONLINE)?);
    assert!(scene.hub.dispatch(OWNER, &body).is_err());
    TIMELINE.with_borrow(|v| assert!(matches!(v.as_slice(), [Notice::Started(a,_),Notice::Applied(b)] if a == b && matches!(a.action, Action::Move { unequip:true,.. }))));
    Ok(())
}

/// A veto and a failed storage write both preserve the worn slot and parent.
///
/// # Errors
///
/// Propagates fixture, transaction or delivery errors.
///
/// # Panics
///
/// Fails on any appearance update, false success, lost slot or added copy.
#[test]
fn worn_deposit_failure_is_atomic() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let item = scene.live().worn_items().next().unwrap().id();
    let before = scene.saved()?.to_character()?;
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |event, _| {
            if matches!(
                event.action,
                Action::Move {
                    unequip: true,
                    reference: ActionId(1),
                    ..
                }
            ) {
                Decision::Cancel
            } else {
                Decision::Allow
            }
        });
    let mut wire = transport()?;
    scene
        .hub
        .dispatch(OWNER, &request(1, item, Root, Bag(FIRST)))?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, reject_transfer(ActionId(1))?.to_vec())]
    );
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(scene.saved()?.to_character()?, before);
    scene.db.execute_batch(
        "CREATE TRIGGER reject_move BEFORE UPDATE ON characters
        BEGIN SELECT RAISE(ABORT,'injected failure'); END;",
    )?;
    let body = request(2, item, Root, Bag(FIRST));
    scene.hub.dispatch(OWNER, &body)?;
    scene.commit()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [
            (
                1,
                BagTransfer::decode(&body)?.reply(ONLINE, Phase::Accepted(288))?
            ),
            (1, reject_transfer(ActionId(2))?.to_vec())
        ]
    );
    assert_eq!(scene.saved()?.to_character()?, before);
    assert!(scene.live().worn(item) && scene.live().in_bag(FIRST, item).is_none());
    Ok(())
}

/// Correlates a bounded refusal with failed transfers only.
///
/// # Errors
///
/// Propagates fixture, transfer or delivery failures.
///
/// # Panics
///
/// Fails on a reflected cancel, duplicate refusal, unbounded output or lost commit.
#[test]
fn refusal_does_not_cancel_an_active_or_applied_reference() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let mut wire = transport()?;
    let body = request(1, scene.item, Root, Bag(FIRST));
    scene.hub.dispatch(OWNER, &body)?;
    scene.hub.decline_transfer(OWNER, &body);
    scene.commit()?;
    scene.hub.decline_transfer(OWNER, &body);
    scene
        .hub
        .decline_transfer(OWNER, &reject_transfer(ActionId(2))?);
    assert_eq!(drain(&mut scene.viewer, &mut wire)?.len(), 4);
    for id in 2..12 {
        let invalid = request(id, scene.item, Root, Bag(SECOND));
        assert!(scene.hub.dispatch(OWNER, &invalid).is_err());
        scene.hub.decline_transfer(OWNER, &invalid);
    }
    let replies = drain(&mut scene.viewer, &mut wire)?;
    assert_eq!(replies.len(), 4);
    for ((channel, body), id) in replies.iter().zip(2..6) {
        assert_eq!((*channel, transfer_rejection(body)?), (1, ActionId(id)));
    }
    assert!(scene.saved()?.in_bag(FIRST, scene.item).is_some());
    Ok(())
}

/// Builds the independent primary-slot request for `item` from `from` to `to`
/// with a session-local `reference`. Loose objects carry their ID in the source.
fn request(reference: u8, item: ItemId, from: Location, to: Location) -> Vec<u8> {
    let mut body = vec![0x86, 0, 120, reference, 1, 0, 0, 0, 0, 0, 1];
    let entry = if matches!(from, Floor(_)) { -1 } else { item.0 };
    body.extend(entry.to_be_bytes());
    for (source, endpoint) in [(true, from), (false, to)] {
        match endpoint {
            Location::Vehicle { .. } => panic!("a bag request cannot name a vehicle"),
            Location::Stationary(key) => {
                body.push(4);
                body.extend(key.square.x.to_be_bytes());
                body.extend(key.square.y.to_be_bytes());
                body.extend(key.square.z.to_be_bytes());
                body.extend(key.object.to_be_bytes());
                body.extend(key.index.to_be_bytes());
            }
            Location::GroundBag { bag, square } => {
                body.push(2);
                body.extend(square.x.to_be_bytes());
                body.extend(square.y.to_be_bytes());
                body.extend(square.z.to_be_bytes());
                body.extend(bag.0.to_be_bytes());
            }
            Root => body.extend([7, 0, 0]),
            Bag(id) => {
                body.extend([8, 0, 0]);
                body.extend(id.0.to_be_bytes());
            }
            Floor(square) => {
                body.push(if source { 2 } else { 9 });
                body.extend(square.x.to_be_bytes());
                body.extend(square.y.to_be_bytes());
                body.extend(square.z.to_be_bytes());
                if source {
                    body.extend(item.0.to_be_bytes());
                } else {
                    body.push(0);
                }
            }
        }
    }
    body.push(0);
    body
}

/// Constructs the owner's expected notification for `reference` and `item`
/// with the exact `from` and `to` endpoints.
fn movement(reference: u8, item: ItemId, from: Location, to: Location) -> Event {
    Event {
        session: OWNER,
        action: Action::Move {
            item,
            reference: ActionId(reference),
            unequip: false,
            from,
            to,
        },
    }
}

/// Executes one move of `item` in `scene` and verifies the entire owner sequence.
///
/// The expected event carries `reference`, `from` and `to`. Both status
/// messages must use the same validated duration in `millis`.
///
/// # Errors
///
/// Propagates invalid requests, missing work, storage errors or bad replies.
///
/// # Panics
///
/// Fails on premature publication, duplicate events, reordered updates,
/// a mismatched endpoint or an unexpected item record.
fn perform(
    scene: &mut Scene,
    reference: u8,
    item: ItemId,
    from: Location,
    to: Location,
    millis: u64,
) -> anyhow::Result<()> {
    let body = request(reference, item, from, to);
    let ground = GroundBagTransfer::decode(&body).ok();
    let root = Container::Inventory(Actor::Online(ONLINE));
    let station = match (from, to) {
        (Root, Location::Stationary(key)) => Some((root, stations::target(key))),
        (Location::Stationary(key), Root) => Some((stations::target(key), root)),
        (Location::Stationary(a), Location::Stationary(b)) => {
            Some((stations::target(a), stations::target(b)))
        }
        (Location::Stationary(a), Floor(s)) => Some((
            stations::target(a),
            Container::Floor([s.x, s.y, i32::from(s.z)]),
        )),
        _ => None,
    };
    let status = |phase| match (station, ground, BagTransfer::decode(&body)) {
        (Some((from, to)), _, _) => Packet::Transfer {
            action: ActionId(reference),
            actor: Actor::Online(ONLINE),
            item,
            from,
            to,
            phase,
        }
        .encode()
        .map_err(|_| Error::Field),
        (_, Some(route), _) => route.reply(ONLINE, phase),
        (_, _, Ok(route)) => route.reply(ONLINE, phase),
        _ => match StationTransfer::decode(&body) {
            Ok(route) => route.reply(ONLINE, phase),
            Err(_) => BagDeposit::decode(&body)?.reply(ONLINE, phase),
        },
    };
    let event = movement(reference, item, from, to);
    let started = Notice::Started(event, Duration::from_millis(millis));
    let ms = i64::try_from(millis)?;
    let mut wire = transport()?;
    TIMELINE.with_borrow_mut(Vec::clear);
    scene.hub.dispatch(OWNER, &body)?;
    TIMELINE.with_borrow(|v| assert_eq!(v.as_slice(), [started]));
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, status(Phase::Accepted(ms))?)]
    );
    let deposit = if matches!(to, Location::GroundBag { .. }) {
        Some(
            ground
                .unwrap()
                .update(scene.live().get(item).unwrap().item())?,
        )
    } else {
        None
    };
    let removal = match from {
        Location::Vehicle { .. } => anyhow::bail!("unexpected vehicle route in a bag transfer"),
        Location::Stationary(key) => Packet::Remove {
            target: stations::target(key),
            item,
        }
        .encode()?,
        Location::GroundBag { .. } => {
            let mut removal = vec![0x86, 0, 126];
            removal.extend(&body[15..29]);
            removal.extend([0, 1]);
            removal.extend(item.0.to_be_bytes());
            removal
        }
        Root => Packet::Remove { target: root, item }.encode()?,
        Bag(bag) => BagTransfer {
            action: ActionId(reference),
            item,
            bag,
            route: BagRoute::Retrieve,
        }
        .removal(ONLINE)?,
        Floor(square) => Response::RemoveItem(Object { square, index: 0 }).encode()?,
    };
    scene.commit()?;
    let addition = match to {
        Location::Vehicle { .. } => anyhow::bail!("unexpected vehicle route in a bag transfer"),
        Location::Stationary(key) => {
            let slots = profiles::stationary_containers(&scene.db, 17, &scene.definitions)?;
            let target = stations::target(key);
            let moved = slots
                .iter()
                .find(|s| s.target == target)
                .unwrap()
                .contents
                .iter()
                .find(|v| v.id() == item)
                .unwrap();
            Packet::Add {
                target,
                groups: vec![Group {
                    item: moved.item(),
                    second: None,
                }],
            }
            .encode()?
        }
        Location::GroundBag { .. } => deposit.unwrap(),
        Root => Packet::Add {
            target: root,
            groups: vec![Group {
                item: scene.live().get(item).unwrap().item(),
                second: None,
            }],
        }
        .encode()?,
        Bag(bag) => BagTransfer {
            action: ActionId(reference),
            item,
            bag,
            route: BagRoute::Store,
        }
        .addition(ONLINE, scene.live().in_bag(bag, item).unwrap().item())?,
        Floor(_) => profiles::floor_drops(&scene.db, 17)?[0].body.clone(),
    };
    assert_eq!(
        drain(&mut scene.viewer, &mut wire)?,
        [(1, removal), (1, addition), (1, status(Phase::Done(ms))?)]
    );
    TIMELINE.with_borrow(|v| assert_eq!(v.as_slice(), [started, Notice::Applied(event)]));
    Ok(())
}

/// Exercises both root routes, a direct move, nested ownership and replay protection.
///
/// # Errors
///
/// Propagates failed admission, protocol, transport or durable state transitions.
///
/// # Panics
///
/// Fails on a stale acknowledgement, public disclosure or lost nested identity.
#[test]
fn private_routes_survive_reload() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let peer = SessionId(31);
    let mut viewer = second(&mut scene, peer)?;
    // A visible observer must be eligible for ordinary public equipment updates.
    let now = Instant::now();
    viewer.refresh(now)?;
    let introduction = viewer
        .tracks
        .get_mut(&ONLINE)
        .unwrap()
        .next(ONLINE, now)?
        .unwrap();
    assert_eq!(introduction.0[2], 7);
    let item = scene.item;
    let original = scene.live().get(item).unwrap().record().to_vec();
    let size = scene.saved()?.to_character()?.len();
    perform(&mut scene, 1, item, Root, Bag(FIRST), 288)?;
    perform(&mut scene, 2, item, Bag(FIRST), Root, 720)?;
    let replay = request(1, item, Root, Bag(FIRST));
    assert!(scene.hub.dispatch(OWNER, &replay).is_err());
    assert!(scene.live().get(item).is_some());
    perform(&mut scene, 3, SECOND, Root, Bag(FIRST), 288)?;
    perform(&mut scene, 4, item, Root, Bag(SECOND), 288)?;
    perform(&mut scene, 5, item, Bag(SECOND), Bag(THIRD), 720)?;
    perform(&mut scene, 6, item, Bag(THIRD), Bag(SECOND), 720)?;
    let saved = scene.saved()?;
    assert_eq!(saved.to_character()?.len(), size);
    assert_eq!(
        saved.get(FIRST).unwrap().ids().collect::<Vec<_>>(),
        [FIRST, SECOND, item]
    );
    assert_eq!(saved.in_bag(SECOND, item).unwrap().record(), original);
    assert!(saved.get(item).is_none());
    assert!(saved.in_bag(FIRST, item).is_none());
    assert!(saved.in_bag(THIRD, item).is_none());
    assert!(profiles::restore_inventory(&scene.db, 17, &scene.definitions)?.is_empty());
    assert!(drain(&mut viewer, &mut transport()?)?.is_empty());
    Ok(())
}

/// Moves a populated bag from another bag onto the floor and into a third bag.
///
/// # Errors
///
/// Propagates dispatch, database, startup scan and transport failures.
///
/// # Panics
///
/// Fails if another actor can claim the same object, an observer gets private
/// updates or a descendant disappears or survives in both places.
#[test]
fn contested_floor_to_bag_preserves_children() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let peer = SessionId(31);
    let mut viewer = second(&mut scene, peer)?;
    let item = scene.item;
    perform(&mut scene, 1, item, Root, Bag(SECOND), 288)?;
    perform(&mut scene, 2, SECOND, Root, Bag(FIRST), 288)?;
    let record = scene
        .live()
        .in_bag(FIRST, SECOND)
        .unwrap()
        .record()
        .to_vec();
    perform(&mut scene, 3, SECOND, Bag(FIRST), Floor(TILE), 1200)?;
    let floor = profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    assert_eq!(floor.len(), 1);
    assert_eq!(floor[0].0.record, record);
    assert_eq!(floor[0].1.ids().collect::<Vec<_>>(), [SECOND, item]);
    assert!(!scene.saved()?.ids().any(|id| id == SECOND || id == item));
    assert_eq!(
        drain(&mut viewer, &mut transport()?)?,
        [(1, floor[0].0.body.clone())]
    );
    let direct = request(4, SECOND, Floor(TILE), Bag(THIRD));
    let deposit = BagDeposit::decode(&direct)?;
    scene.hub.members.get_mut(&OWNER).unwrap().position[0] += 5.0;
    assert!(scene.hub.dispatch(OWNER, &direct).is_err());
    scene.hub.members.get_mut(&OWNER).unwrap().position = POSITION;
    TIMELINE.with_borrow_mut(Vec::clear);
    scene.hub.dispatch(OWNER, &direct)?;
    assert!(scene.hub.dispatch(peer, &pickup(SECOND)).is_err());
    assert!(scene.hub.dispatch(OWNER, &direct).is_err());
    assert_eq!(profiles::floor_drops(&scene.db, 17)?.len(), 1);
    scene.commit()?;
    let saved = scene.saved()?;
    let child = saved.in_bag(THIRD, SECOND).unwrap();
    assert_eq!(child.record(), record);
    assert_eq!(saved.ids().filter(|&id| id == item).count(), 1);
    let removal = Response::RemoveItem(Object {
        square: TILE,
        index: 0,
    })
    .encode()?;
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [
            (1, deposit.reply(ONLINE, Phase::Accepted(1000))?),
            (1, removal.clone()),
            (1, deposit.destination().addition(ONLINE, child.item())?),
            (1, deposit.reply(ONLINE, Phase::Done(1000))?),
        ]
    );
    assert_eq!(drain(&mut viewer, &mut transport()?)?, [(1, removal)]);
    assert!(scene.hub.dispatch(peer, &pickup(SECOND)).is_err());
    let event = movement(4, SECOND, Floor(TILE), Bag(THIRD));
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [
                Notice::Started(event, Duration::from_secs(1)),
                Notice::Applied(event)
            ]
        )
    });
    assert!(profiles::restore_inventory(&scene.db, 17, &scene.definitions)?.is_empty());
    assert!(scene.hub.items.viewers.is_empty() && scene.hub.items.chunks.is_empty());
    Ok(())
}

/// Checks that invalid trees and forged requests never reach plugin policy.
///
/// # Errors
///
/// Propagates valid setup, storage and delivery failures.
///
/// # Panics
///
/// Fails on an unauthorized transfer, changed ownership or policy dispatch.
#[test]
fn rejects_forgery_cycles_and_incorrect_parents() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let peer = SessionId(31);
    let _viewer = second(&mut scene, peer)?;
    let item = scene.item;
    perform(&mut scene, 1, SECOND, Root, Bag(FIRST), 288)?;
    perform(&mut scene, 2, item, Root, Bag(SECOND), 288)?;
    let saved = scene.saved()?.to_character()?;
    TIMELINE.with_borrow_mut(Vec::clear);
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |_, _| panic!("unvalidated move reached policy"));
    // An owned worn layer is a valid direct drag. A peer's worn layer is not.
    let foreign = scene.hub.members[&peer]
        .inventory
        .as_ref()
        .unwrap()
        .1
        .worn_items()
        .next()
        .unwrap()
        .id();
    let worn = scene.live().worn_items().next().unwrap().id();
    let valid = request(3, item, Bag(SECOND), Root);
    let mut forged_slot = valid.clone();
    forged_slot[6] = 1;
    let mut forged_count = valid.clone();
    forged_count[10] = 2;
    for body in [
        forged_slot,
        forged_count,
        request(3, foreign, Root, Bag(FIRST)),
        request(3, worn, Root, Bag(worn)),
        request(3, item, Bag(FIRST), Root),
        request(3, item, Bag(SECOND), Bag(SECOND)),
        request(3, FIRST, Root, Bag(SECOND)),
        request(3, THIRD, Root, Bag(SECOND)),
        request(3, item, Bag(SECOND), Bag(worn)),
        request(3, item, Bag(SECOND), Floor(Square { x: 1203, ..TILE })),
        request(3, item, Floor(TILE), Bag(THIRD)),
        request(3, ItemId(999), Bag(SECOND), Root),
    ] {
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
    }
    assert!(scene.hub.dispatch(peer, &valid).is_err());
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(scene.saved()?.to_character()?, saved);
    assert_eq!(scene.live().to_character()?, saved);
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    TIMELINE.with_borrow(|v| assert!(v.is_empty()));
    Ok(())
}

/// Verifies veto, invalid mutation, ordered duration changes and client cancellation.
///
/// # Errors
///
/// Propagates fixture, request, rejection or delivery failures.
///
/// # Panics
///
/// Fails on any duplicate outcome, wrong cancellation namespace or altered save.
#[test]
fn policy_and_client_cancellation() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let item = scene.item;
    let before = scene.saved()?.to_character()?;
    let events = Arc::get_mut(&mut scene.hub.events).unwrap();
    events.before(10, |_, edit| {
        let Edit::Duration(duration) = edit else {
            panic!("missing duration")
        };
        **duration += Duration::from_millis(5);
        Decision::Allow
    });
    events.before(-10, |event, edit| {
        let Action::Move { reference, .. } = event.action else {
            panic!("wrong action")
        };
        let Edit::Duration(duration) = edit else {
            panic!("missing duration")
        };
        assert_eq!(**duration, Duration::from_millis(288));
        match reference.0 {
            1 => return Decision::Cancel,
            2 => **duration = Duration::from_secs(30),
            _ => **duration = Duration::from_millis(200),
        }
        Decision::Allow
    });
    let store = |id| request(id, item, Root, Bag(FIRST));
    let event = |id| movement(id, item, Root, Bag(FIRST));
    scene.hub.dispatch(OWNER, &store(1))?;
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, reject_transfer(ActionId(1))?.to_vec())]
    );
    assert!(scene.hub.dispatch(OWNER, &store(2)).is_err());
    assert!(scene.hub.items.pending.is_empty());
    scene.hub.dispatch(OWNER, &store(3))?;
    let acceptance = BagTransfer::decode(&store(3))?.reply(ONLINE, Phase::Accepted(205))?;
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, acceptance)]
    );
    scene
        .hub
        .dispatch(OWNER, &Packet::Cancel(ActionId(3)).encode()?)?;
    scene.hub.dispatch(OWNER, &reject_transfer(ActionId(2))?)?;
    assert!(scene.hub.items.pending.contains_key(&OWNER));
    for _ in 0..2 {
        scene.hub.dispatch(OWNER, &reject_transfer(ActionId(3))?)?;
    }
    assert!(scene.hub.items.pending.is_empty());
    assert!(drain(&mut scene.viewer, &mut transport()?)?.is_empty());
    assert_eq!(scene.saved()?.to_character()?, before);
    assert_eq!(scene.live().to_character()?, before);
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [
                Notice::Cancelled(event(1)),
                Notice::Rejected(event(2)),
                Notice::Started(event(3), Duration::from_millis(205)),
                Notice::Cancelled(event(3)),
            ]
        )
    });
    perform(&mut scene, 4, item, Root, Bag(FIRST), 205)?;
    Ok(())
}

/// A failed private move must use the transaction rejection despite touching no floor row.
///
/// # Errors
///
/// Propagates fixture, request, database and delivery errors.
///
/// # Panics
///
/// Fails on an ID 122 refusal, a partial content update or a changed parent.
#[test]
fn private_rollback_preserves_the_original_parent() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let item = scene.item;
    perform(&mut scene, 1, item, Root, Bag(FIRST), 288)?;
    let before = scene.saved()?.to_character()?;
    scene.db.execute_batch(
        "CREATE TRIGGER reject_move BEFORE UPDATE ON characters
         BEGIN SELECT RAISE(ABORT,'injected failure'); END;",
    )?;
    TIMELINE.with_borrow_mut(Vec::clear);
    let body = request(2, item, Bag(FIRST), Bag(SECOND));
    scene.hub.dispatch(OWNER, &body)?;
    scene.commit()?;
    let accepted = BagDeposit::decode(&body)?.reply(ONLINE, Phase::Accepted(720))?;
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, accepted), (1, reject_transfer(ActionId(2))?.to_vec())]
    );
    assert_eq!(scene.saved()?.to_character()?, before);
    assert_eq!(scene.live().to_character()?, before);
    assert!(scene.live().in_bag(FIRST, item).is_some());
    assert!(scene.live().in_bag(SECOND, item).is_none());
    assert!(scene.hub.members[&OWNER].changes.is_some());
    let event = movement(2, item, Bag(FIRST), Bag(SECOND));
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [
                Notice::Started(event, Duration::from_millis(720)),
                Notice::Rejected(event)
            ]
        )
    });
    Ok(())
}

/// Checks that a failed SQLite claim rolls back the previously written character.
///
/// # Errors
///
/// Propagates request, setup, trigger and durable state errors.
///
/// # Panics
///
/// Fails on false success, stale reservations or losing the only floor copy.
#[test]
fn failed_claim_returns_rejection_and_preserves_floor() -> anyhow::Result<()> {
    let mut scene = issued()?;
    let item = scene.item;
    perform(&mut scene, 1, item, Root, Bag(FIRST), 288)?;
    perform(&mut scene, 2, item, Bag(FIRST), Floor(TILE), 1200)?;
    let before = scene.saved()?.to_character()?;
    let placement = profiles::floor_drops(&scene.db, 17)?[0].body.clone();
    scene.db.execute_batch(
        "CREATE TRIGGER reject_claim BEFORE DELETE ON floor_drops
         BEGIN SELECT RAISE(ABORT,'injected failure'); END;",
    )?;
    TIMELINE.with_borrow_mut(Vec::clear);
    let claim = request(3, item, Floor(TILE), Bag(SECOND));
    scene.hub.dispatch(OWNER, &claim)?;
    scene.commit()?;
    let accepted = BagDeposit::decode(&claim)?.reply(ONLINE, Phase::Accepted(1000))?;
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, accepted), (1, reject_transfer(ActionId(3))?.to_vec())]
    );
    assert!(scene.hub.members[&OWNER].changes.is_some());
    assert_eq!(scene.saved()?.to_character()?, before);
    assert_eq!(scene.live().to_character()?, before);
    assert_eq!(profiles::floor_drops(&scene.db, 17)?[0].body, placement);
    assert_eq!(scene.hub.items.square(TILE).next().unwrap().row.item, item);
    let event = movement(3, item, Floor(TILE), Bag(SECOND));
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.as_slice(),
            [
                Notice::Started(event, Duration::from_secs(1)),
                Notice::Rejected(event)
            ]
        )
    });
    scene.db.execute_batch("DROP TRIGGER reject_claim")?;
    perform(&mut scene, 4, item, Floor(TILE), Bag(SECOND), 1000)?;
    assert!(profiles::floor_drops(&scene.db, 17)?.is_empty());
    Ok(())
}

/// Compares departure before and after the database work becomes irrevocable.
///
/// # Errors
///
/// Propagates inventory, transport and worker queue failures.
///
/// # Panics
///
/// Fails if a stale generation revives a cancelled action or if a late
/// cancellation prevents the sole committed outcome from being observed.
#[test]
fn departure_and_late_cancellation() -> anyhow::Result<()> {
    for submitted in [false, true] {
        let mut scene = issued()?;
        let item = scene.item;
        let body = request(1, item, Root, Bag(FIRST));
        let event = movement(1, item, Root, Bag(FIRST));
        scene.hub.dispatch(OWNER, &body)?;
        let (jobs, mut rx) = mpsc::channel(1);
        if submitted {
            scene.expire(&jobs);
            scene.hub.dispatch(OWNER, &reject_transfer(ActionId(1))?)?;
            assert!(scene.hub.items.pending.contains_key(&OWNER));
        }
        scene.hub.leave(OWNER);
        assert!(scene.hub.dispatch(OWNER, &body).is_err());
        if submitted {
            let Work::Inventory(job) = rx.try_recv()? else {
                panic!("missing commit")
            };
            job.run(&mut scene.db);
        }
        scene.hub.settle(&jobs, 17, Duration::ZERO);
        assert!(scene.hub.items.pending.is_empty() && rx.is_empty());
        let saved = scene.saved()?;
        assert_eq!(saved.in_bag(FIRST, item).is_some(), submitted);
        assert_eq!(saved.get(item).is_some(), !submitted);
        let started = Notice::Started(event, Duration::from_millis(288));
        let expected = if submitted {
            [started, Notice::Left(OWNER), Notice::Applied(event)]
        } else {
            [started, Notice::Cancelled(event), Notice::Left(OWNER)]
        };
        TIMELINE.with_borrow(|v| assert_eq!(v.as_slice(), expected));
    }
    Ok(())
}
