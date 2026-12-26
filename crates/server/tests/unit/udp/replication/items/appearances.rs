//! Authoritative appearances from spatial visibility and mapped inventory changes.

use super::*;

/// Extracts only reliable visual packets while draining all inventory notices.
///
/// # Errors
///
/// Propagates transport setup, delivery or malformed datagram errors.
///
/// # Panics
///
/// Fails on an unexpected datagram or delivery mode.
fn visuals(viewer: &mut Viewer) -> anyhow::Result<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    viewer
        .delivery
        .poll(&viewer.tracks, &mut transport()?, &mut out, 16)?;
    let mut packets = Vec::new();
    for datagram in out {
        let Datagram::Data { records, .. } = Datagram::decode(&datagram)? else {
            panic!("expected data")
        };
        for record in records {
            if matches!(record.body, [0x86, 0, 205 | 211, ..]) {
                assert!(matches!(record.delivery, Delivery::Reliable(_)));
                packets.push(record.body.to_vec());
            }
        }
    }
    Ok(packets)
}

/// Checks indexed plant entry, visibility, deterministic style and duplicate suppression.
///
/// # Errors
///
/// Propagates fixture, appearance initialization and transport failures.
///
/// # Panics
///
/// Fails on a missing plant, duplicate playback or a style outside the expected family.
#[test]
fn indoor_plant_visibility() -> anyhow::Result<()> {
    let (mut scene, mut peer) = populated()?;
    scene.hub.windows =
        crate::udp::replication::windows::Changes::default().with_indoor_plants(17)?;
    let here = [341.5, 9828.5, 0.0];
    scene.hub.members.get_mut(&OWNER).unwrap().position = here;
    let (jobs, _rx) = mpsc::channel(1);
    scene.hub.visible_floor(OWNER, None);
    scene.hub.visible_floor(PEER, None);
    scene.hub.settle_windows(&jobs, 17);
    let plant = Response::Sprite {
        object: Object {
            square: Square {
                x: 341,
                y: 9828,
                z: 0,
            },
            index: 1,
        },
        sprite: protocol::objects::SpriteId(69641),
    }
    .encode()?;
    assert_eq!(visuals(&mut scene.viewer)?, std::slice::from_ref(&plant));
    assert!(!visuals(&mut peer)?.contains(&plant));
    scene.hub.visible_floor(OWNER, Some(here));
    scene.hub.settle_windows(&jobs, 17);
    assert!(visuals(&mut scene.viewer)?.is_empty());
    assert_eq!(world::geometry::indoor_plants().count(), 518);
    Ok(())
}

/// Verifies disclosure, one durable deposit, removal and the primary slot boundary.
///
/// # Errors
///
/// Propagates database, transport, fixture and gameplay failures.
///
/// # Panics
///
/// Fails on early publication, wrong overlay, stale contents or unauthorized disclosure.
#[test]
fn fridge_disclosure_and_commit() -> anyhow::Result<()> {
    let (mut scene, mut peer) = populated()?;
    let key = StationKey {
        square: Square {
            x: 400,
            y: 9858,
            z: 0,
        },
        object: 2,
        index: 0,
    };
    let object = Object {
        square: key.square,
        index: 2,
    };
    let empty = Response::Overlay { object, name: "" }.encode()?;
    assert_eq!(empty.len(), 33);
    assert_eq!(&empty[15..17], &[0, 0]);
    let few = Response::Overlay {
        object,
        name: "food_01_62",
    }
    .encode()?;
    let query = [
        0x86, 0, 134, 0, 0, 4, 0, 0, 1, 144, 0, 0, 38, 130, 0, 0, 2, 0, 0,
    ];
    for id in [OWNER, PEER] {
        scene.hub.members.get_mut(&id).unwrap().position = [400.5, 9858.5, 0.0];
        scene.hub.dispatch(id, &query)?;
        scene.hub.dispatch(id, &query)?;
    }
    assert!(visuals(&mut scene.viewer)?.is_empty());
    resolve(&mut scene)?;
    for viewer in [&mut scene.viewer, &mut peer] {
        assert_eq!(visuals(viewer)?, std::slice::from_ref(&empty));
    }
    let item = scene.live().worn_items().next().unwrap().id();
    let endpoint = Location::Stationary(key);
    scene
        .hub
        .dispatch(OWNER, &request(1, item, Root, endpoint))?;
    assert!(visuals(&mut peer)?.is_empty());
    scene.commit()?;
    for viewer in [&mut scene.viewer, &mut peer] {
        assert_eq!(visuals(viewer)?, std::slice::from_ref(&few));
    }
    scene
        .hub
        .dispatch(OWNER, &request(2, item, endpoint, Root))?;
    scene.commit()?;
    assert_eq!(visuals(&mut peer)?, [empty]);
    let mut freezer = query;
    freezer[18] = 1;
    scene.hub.dispatch(OWNER, &freezer)?;
    resolve(&mut scene)?;
    assert_eq!(visuals(&mut scene.viewer)?.len(), 1);
    Ok(())
}
