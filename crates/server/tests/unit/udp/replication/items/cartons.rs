//! End-to-end synthetic cursor actions through the worker, tick and two observers.

use super::*;
use protocol::objects::furniture::Placement;
use world::furniture::{Address, Layout};

/// Original empty carton on an otherwise clear floor.
const BOX: Address = Address {
    square: [10608, 9964, 1],
    object: 1,
};
/// Adjacent bare floor, in the same eight-tile chunk.
const DEST: Address = Address {
    square: [10609, 9964, 1],
    object: 1,
};

/// Returns the stationary primary endpoint corresponding to `address`.
fn endpoint(address: Address) -> StationKey {
    StationKey {
        square: Square {
            x: address.square[0],
            y: 9964,
            z: 1,
        },
        object: 1,
        index: 0,
    }
}

/// Builds a cursor request from reference `id` and an optional owned `item`.
///
/// The carried item selects placement. The sprite has no directional faces.
///
/// # Panics
///
/// Fails if a synthetic string exceeds the length prefix.
fn cursor(id: u8, item: Option<ItemId>) -> Vec<u8> {
    let mut body = vec![0x86, 0, 122, id, 1, 0, 0];
    let text = |body: &mut Vec<u8>, value: &str| {
        body.extend(u16::try_from(value.len()).unwrap().to_be_bytes());
        body.extend(value.as_bytes());
    };
    let key = |body: &mut Vec<u8>, name: &str, tag: u8| {
        body.push(1);
        text(body, name);
        body.push(tag);
    };
    text(&mut body, "ISMoveablesAction");
    text(&mut body, "");
    body.extend(8_i32.to_be_bytes());
    key(&mut body, "character", 8);
    body.extend([0, 4, 0]);
    key(&mut body, "square", 13);
    let x = if item.is_some() { 10609_i32 } else { 10608 };
    body.extend(x.to_be_bytes());
    body.extend([0, 0, 38, 236, 1]);
    key(&mut body, "mode", 1);
    text(&mut body, if item.is_some() { "place" } else { "pickup" });
    key(&mut body, "origSpriteName", 1);
    text(&mut body, "furniture_storage_02_18");
    key(&mut body, "object", if item.is_some() { 27 } else { 7 });
    if item.is_none() {
        body.extend([1, 0, 1]);
        body.extend(x.to_be_bytes());
        body.extend([0, 0, 38, 236, 1]);
    }
    key(&mut body, "direction", 27);
    key(&mut body, "item", if item.is_some() { 6 } else { 27 });
    if let Some(item) = item {
        body.extend([7, 0, 0]);
        body.extend(item.0.to_be_bytes());
    }
    key(&mut body, "moveCursor", 3);
    body.extend(0_i32.to_be_bytes());
    body
}

/// Introduces both players to one eligible carton, using a seed matching `empty`.
///
/// # Errors
///
/// Propagates setup, inventory, disclosure and delivery errors.
///
/// # Panics
///
/// Requires both actors, a suitable seed and an unambiguous carton.
fn ready(empty: bool) -> anyhow::Result<(Scene, Viewer)> {
    let (mut scene, mut peer) = populated()?;
    scene.definitions = crate::wardrobe::world_dictionary()?.1;
    let slot = world::storage::lookup(BOX.square, 1, 0).unwrap();
    let seed = (0_i64..128)
        .map(|i| (i << 32) + 17)
        .find(|seed| {
            world::loot::roll(seed.cast_unsigned(), BOX.square, 1, 0, slot.profile, 25).is_empty()
                == empty
        })
        .unwrap();
    scene.db.execute("UPDATE world_state SET seed=?1", [seed])?;
    scene.hub.restore_cartons(
        Layout::default(),
        Arc::new(crate::wardrobe::world_dictionary()?.1),
    )?;
    for id in [OWNER, PEER] {
        let position = [10608.5, 9964.5, 1.0];
        scene.hub.members.get_mut(&id).unwrap().position = position;
        scene.hub.index.upsert(id, position, 13);
        scene.hub.open_station(id, endpoint(BOX))?;
    }
    resolve(&mut scene)?;
    for viewer in [&mut scene.viewer, &mut peer] {
        assert_eq!(drain(viewer, &mut transport()?)?.len(), 1);
    }
    TIMELINE.with_borrow_mut(Vec::clear);
    Ok((scene, peer))
}

/// Checks owner replies, neighbor updates, restart and the immutable loot origin.
///
/// # Errors
///
/// Propagates cursor, transaction, placement and storage errors.
///
/// # Panics
///
/// Fails on duplicated ownership, public item disclosures or inactive addresses.
#[test]
fn carton_cursor_exchange() -> anyhow::Result<()> {
    let (mut scene, mut peer) = ready(true)?;
    let pickup = cursor(5, None);
    scene.hub.dispatch(OWNER, &pickup)?;
    assert!(scene.hub.dispatch(OWNER, &pickup).is_err());
    let mut contested = pickup.clone();
    contested[46] = 8;
    scene.hub.dispatch(PEER, &contested)?;
    assert_eq!(drain(&mut peer, &mut transport()?)?.len(), 1);
    scene.commit()?;
    let owner = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(
        owner.iter().map(|(_, b)| b[2]).collect::<Vec<_>>(),
        [122, 125, 132, 122]
    );
    assert_eq!(drain(&mut peer, &mut transport()?)?, [owner[2].clone()]);
    let id = scene
        .saved()?
        .items()
        .iter()
        .find(|i| i.carton_sprite() == Some(95250))
        .unwrap()
        .id();
    assert!(scene.hub.open_station(PEER, endpoint(BOX)).is_err());
    assert!(
        scene
            .hub
            .dispatch(OWNER, &Scene::transfer(id, DEST.square)?)
            .is_err()
    );
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    let layout = profiles::restore_cartons(&scene.db, 17)?;
    assert!(layout.at(BOX).is_none());
    assert_eq!(layout.carried_count(), 1);
    let place = cursor(6, Some(id));
    scene.hub.dispatch(OWNER, &place)?;
    scene.commit()?;
    let owner = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(
        owner.iter().map(|(_, b)| b[2]).collect::<Vec<_>>(),
        [122, 129, 126, 122]
    );
    assert_eq!(
        Placement::decode_moved_carton(&owner[1].1)?.object.square,
        endpoint(DEST).square
    );
    assert_eq!(drain(&mut peer, &mut transport()?)?, [owner[1].clone()]);
    assert!(scene.hub.dispatch(OWNER, &place).is_err());
    assert!(scene.saved()?.get(id).is_none());
    assert!(scene.hub.open_station(OWNER, endpoint(BOX)).is_err());
    resolve(&mut scene)?;
    let view = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(
        view[0].1,
        Packet::Add {
            target: target(endpoint(DEST)),
            groups: Vec::new()
        }
        .encode()?
    );
    let deposited = scene.live().items()[0].id();
    let deposit = request(8, deposited, Root, Location::Stationary(endpoint(DEST)));
    scene.hub.dispatch(OWNER, &deposit)?;
    scene.commit()?;
    profiles::restore_inventory(&scene.db, 17, &scene.definitions)?;
    let layout = profiles::restore_cartons(&scene.db, 17)?;
    assert!(layout.at(BOX).is_none());
    assert_eq!(layout.at(DEST).unwrap().origin, BOX);
    // Re-admission in a fresh hub must project the new object and its contents
    // using the active address while keeping the original storage row.
    scene.hub = Hub::default();
    scene
        .hub
        .restore_cartons(layout, Arc::new(crate::wardrobe::world_dictionary()?.1))?;
    let saved = scene.saved()?;
    let (mut presence, viewer) = Presence::pair(OnlineId(4), "Owner", 13, saved.appearance()?, 16);
    presence.inventory = Some((PlayerId(1), saved));
    scene.viewer = viewer;
    scene.hub.enter(OWNER, [10608.5, 9964.5, 1.0], presence);
    resolve(&mut scene)?;
    let reloaded = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(reloaded.len(), 3);
    assert!(reloaded[..2].iter().any(|(_, b)| b[2] == 132));
    assert!(reloaded[..2].iter().any(|(_, b)| b == &owner[1].1));
    assert_eq!(reloaded[2].1[2], 125);
    assert!(scene.hub.open_station(OWNER, endpoint(BOX)).is_err());
    assert_eq!(
        profiles::discover(&mut scene.db, 17, target(endpoint(BOX)), &scene.definitions)?.contents
            [0]
        .id(),
        deposited
    );
    let rows: i64 =
        scene
            .db
            .query_row("SELECT count(*) FROM stationary_containers", [], |row| {
                row.get(0)
            })?;
    assert_eq!(rows, 1);
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.iter()
                .filter(|n| matches!(
                    n,
                    Notice::Applied(Event {
                        action: Action::Furniture { .. },
                        ..
                    })
                ))
                .count(),
            2
        )
    });
    Ok(())
}

/// Rejects full furniture and cancels an empty pickup without moving the object.
///
/// # Errors
///
/// Propagates setup, action and delivery failures.
///
/// # Panics
///
/// Fails on false completion, changed ownership or an active reservation.
#[test]
fn carton_cursor_refusals() -> anyhow::Result<()> {
    let (mut full, _peer) = ready(false)?;
    full.hub.dispatch(OWNER, &cursor(2, None))?;
    assert_eq!(
        drain(&mut full.viewer, &mut transport()?)?,
        [(1, reject_action(ActionId(2), OnlineId(4))?.to_vec())]
    );
    assert!(full.hub.items.pending.is_empty());
    let (mut scene, _peer) = ready(true)?;
    Arc::get_mut(&mut scene.hub.events)
        .unwrap()
        .before(0, |event, _| match event.action {
            Action::Furniture {
                reference: ActionId(2),
                ..
            } => Decision::Cancel,
            _ => Decision::Allow,
        });
    let old = scene.saved()?.to_character()?;
    scene.hub.dispatch(OWNER, &cursor(2, None))?;
    assert!(scene.hub.items.pending.is_empty());
    scene.hub.dispatch(OWNER, &cursor(3, None))?;
    scene.hub.dispatch(OWNER, &[0x86, 0, 121, 3, 0, 0, 0])?;
    assert!(scene.hub.items.pending.is_empty());
    assert!(scene.hub.dispatch(OWNER, &cursor(3, None)).is_err());
    scene.hub.dispatch(OWNER, &cursor(4, None))?;
    scene.hub.leave(OWNER);
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(scene.saved()?.to_character()?, old);
    assert_eq!(
        profiles::restore_cartons(&scene.db, 17)?.changes().count(),
        0
    );
    TIMELINE.with_borrow(|v| {
        assert_eq!(
            v.iter()
                .filter(|n| matches!(
                    n,
                    Notice::Cancelled(Event {
                        action: Action::Furniture { .. },
                        ..
                    })
                ))
                .count(),
            3
        )
    });
    Ok(())
}

/// Repacking a pristine server carton cannot create another roll or leave a copy.
///
/// # Errors
///
/// Propagates setup, cursor, persistence and delivery failures.
///
/// # Panics
///
/// Fails on a stale object, duplicate location or failed return home.
#[test]
fn carton_return_home() -> anyhow::Result<()> {
    let (mut scene, _peer) = ready(true)?;
    // Leave both the original and the destination tile free for placement.
    for member in scene.hub.members.values_mut() {
        member.position[1] = 9963.5;
    }
    for (cycle, (from, to)) in [(BOX, DEST), (DEST, BOX)].into_iter().enumerate() {
        let mut pickup = cursor(u8::try_from(cycle * 2 + 1)?, None);
        // The primary square and nested NetObject must agree.
        let source = BOX.square[0].to_be_bytes();
        let indices: Vec<_> = pickup
            .windows(4)
            .enumerate()
            .filter_map(|(i, b)| (b == source).then_some(i))
            .collect();
        assert_eq!(indices.len(), 2);
        for i in indices {
            pickup[i..i + 4].copy_from_slice(&from.square[0].to_be_bytes());
        }
        scene.hub.dispatch(OWNER, &pickup)?;
        scene.commit()?;
        let item = scene
            .live()
            .items()
            .iter()
            .find(|i| i.carton_sprite() == Some(95250))
            .unwrap()
            .id();
        let mut place = cursor(u8::try_from(cycle * 2 + 2)?, Some(item));
        place[58..62].copy_from_slice(&to.square[0].to_be_bytes());
        scene.hub.dispatch(OWNER, &place)?;
        scene.commit()?;
        resolve(&mut scene)?;
        drain(&mut scene.viewer, &mut transport()?)?;
        assert!(scene.hub.items.furniture.at(from).is_none());
        assert_eq!(scene.hub.items.furniture.at(to).unwrap().origin, BOX);
    }
    let layout = profiles::restore_cartons(&scene.db, 17)?;
    assert_eq!(layout.at(BOX).unwrap().version, 4);
    assert!(layout.at(DEST).is_none());
    assert_eq!(layout.carried_count(), 0);
    Ok(())
}

/// Bounds duration edits and rechecks the tile after the acceptance delay.
///
/// # Errors
///
/// Propagates setup, delivery and request failures.
///
/// # Panics
///
/// Fails on a bypassed edit, an invalid acceptance or a remote commit.
#[test]
fn carton_policy_and_distance() -> anyhow::Result<()> {
    let (mut scene, _peer) = ready(true)?;
    let policy = Arc::get_mut(&mut scene.hub.events).unwrap();
    policy.before(-1, |event, edit| {
        if let (Action::Furniture { reference, .. }, Edit::Duration(value)) = (event.action, edit) {
            **value = if reference == ActionId(1) {
                Duration::from_secs(31)
            } else {
                Duration::from_millis(450)
            };
        }
        Decision::Allow
    });
    scene.hub.dispatch(OWNER, &cursor(1, None))?;
    assert!(scene.hub.items.pending.is_empty());
    scene.hub.dispatch(OWNER, &cursor(2, None))?;
    let responses = drain(&mut scene.viewer, &mut transport()?)?;
    assert_eq!(responses[0].1, reject_action(ActionId(1), OnlineId(4))?);
    assert_eq!(
        responses[1].1,
        Packet::TimedResult {
            action: ActionId(2),
            player: OnlineId(4),
            duration: Some(450)
        }
        .encode()?
    );
    scene.hub.members.get_mut(&OWNER).unwrap().position[2] = 0.0;
    let (jobs, rx) = mpsc::channel(1);
    scene.expire(&jobs);
    assert!(rx.is_empty() && scene.hub.items.pending.is_empty());
    assert_eq!(
        drain(&mut scene.viewer, &mut transport()?)?,
        [(1, reject_action(ActionId(2), OnlineId(4))?.to_vec())]
    );
    assert!(scene.hub.dispatch(OWNER, &cursor(2, None)).is_err());
    assert_eq!(scene.hub.items.furniture.changes().count(), 0);
    Ok(())
}

/// Another player stepping into the placement tile cancels the write.
///
/// # Errors
///
/// Propagates setup, cursor, inventory and storage failures.
///
/// # Panics
///
/// Fails on placement through an occupant or loss of the carried package.
#[test]
fn carton_occupied_destination() -> anyhow::Result<()> {
    let (mut scene, _peer) = ready(true)?;
    scene.hub.dispatch(OWNER, &cursor(1, None))?;
    scene.commit()?;
    let item = scene
        .live()
        .items()
        .iter()
        .find(|i| i.carton_sprite() == Some(95250))
        .unwrap()
        .id();
    scene.hub.dispatch(OWNER, &cursor(2, Some(item)))?;
    scene.hub.members.get_mut(&PEER).unwrap().position[0] = 10609.25;
    let (jobs, rx) = mpsc::channel(1);
    scene.expire(&jobs);
    assert!(rx.is_empty() && scene.hub.items.pending.is_empty());
    scene.hub.dispatch(OWNER, &cursor(3, Some(item)))?;
    assert!(scene.hub.items.pending.is_empty());
    assert_eq!(
        scene.saved()?.get(item).unwrap().carton_sprite(),
        Some(95250)
    );
    Ok(())
}
