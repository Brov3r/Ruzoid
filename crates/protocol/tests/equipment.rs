//! Direction, framing and identity checks for the M and N equipment fixtures.

mod coverage;

use protocol::{
    connected::OnlineId,
    equipment::{
        ActionId, Actor, Container, Error, ItemId, Packet, Phase, Source,
        Source::{Client, Server},
        empty_hands,
    },
};

/// Captured complete envelopes with synthetic item details and identities.
const CASES: &[(Source, u16, &[u8])] = &[
    (Client, 16, include_bytes!("fixtures/equipment/human.bin")),
    (
        Server,
        16,
        include_bytes!("fixtures/equipment/human-remote.bin"),
    ),
    (
        Client,
        17,
        include_bytes!("fixtures/equipment/clothing.bin"),
    ),
    (
        Server,
        17,
        include_bytes!("fixtures/equipment/clothing-remote.bin"),
    ),
    (
        Client,
        18,
        include_bytes!("fixtures/equipment/layers-weapon.bin"),
    ),
    (Server, 18, include_bytes!("fixtures/equipment/layers.bin")),
    (Client, 19, include_bytes!("fixtures/equipment/clear.bin")),
    (Server, 19, include_bytes!("fixtures/equipment/cleared.bin")),
    (Client, 19, include_bytes!("fixtures/equipment/equip.bin")),
    (
        Server,
        19,
        include_bytes!("fixtures/equipment/equipped.bin"),
    ),
    (
        Server,
        19,
        include_bytes!("fixtures/equipment/equipped-small.bin"),
    ),
    (
        Client,
        19,
        include_bytes!("fixtures/equipment/unassigned.bin"),
    ),
    (Client, 120, include_bytes!("fixtures/equipment/put.bin")),
    (
        Server,
        120,
        include_bytes!("fixtures/equipment/put-accept.bin"),
    ),
    (
        Server,
        120,
        include_bytes!("fixtures/equipment/put-done.bin"),
    ),
    (Client, 120, include_bytes!("fixtures/equipment/take.bin")),
    (Client, 120, include_bytes!("fixtures/equipment/drop.bin")),
    (
        Server,
        120,
        include_bytes!("fixtures/equipment/drop-accept.bin"),
    ),
    (Client, 121, include_bytes!("fixtures/equipment/cancel.bin")),
    (Client, 122, include_bytes!("fixtures/equipment/action.bin")),
    (
        Server,
        122,
        include_bytes!("fixtures/equipment/indefinite.bin"),
    ),
    (
        Server,
        122,
        include_bytes!("fixtures/equipment/accepted.bin"),
    ),
    (Server, 122, include_bytes!("fixtures/equipment/done.bin")),
    (Client, 122, include_bytes!("fixtures/equipment/tool.bin")),
    (
        Client,
        122,
        include_bytes!("fixtures/equipment/body-part.bin"),
    ),
    (Client, 122, include_bytes!("fixtures/equipment/object.bin")),
    (
        Client,
        122,
        include_bytes!("fixtures/equipment/inventory.bin"),
    ),
    (Server, 125, include_bytes!("fixtures/equipment/add.bin")),
    (
        Server,
        125,
        include_bytes!("fixtures/equipment/add-world.bin"),
    ),
    (
        Server,
        125,
        include_bytes!("fixtures/equipment/add-body.bin"),
    ),
    (Server, 125, include_bytes!("fixtures/equipment/stack.bin")),
    (Server, 126, include_bytes!("fixtures/equipment/remove.bin")),
    (
        Server,
        126,
        include_bytes!("fixtures/equipment/remove-world.bin"),
    ),
    (Client, 149, include_bytes!("fixtures/equipment/fields.bin")),
    (
        Server,
        149,
        include_bytes!("fixtures/equipment/fields-page.bin"),
    ),
    (
        Server,
        149,
        include_bytes!("fixtures/equipment/fields-short.bin"),
    ),
];

/// Returns the expected packet number for the decoded `packet` variant.
fn kind(packet: &Packet<'_>) -> u16 {
    match packet {
        Packet::HumanVisual { .. } => 16,
        Packet::Clothing { .. } => 17,
        Packet::Visuals { .. } => 18,
        Packet::EquipRequest { .. } | Packet::Equip { .. } => 19,
        Packet::Transfer { .. } => 120,
        Packet::Cancel(_) => 121,
        Packet::TimedRequest { .. } | Packet::TimedResult { .. } => 122,
        Packet::Add { .. } => 125,
        Packet::Remove { .. } => 126,
        Packet::ItemFields { .. } => 149,
    }
}

/// Checks the variant, exact framing and full encoded form of every captured case.
///
/// # Errors
///
/// Propagates an unexpected fixture decoding or serialization failure.
///
/// # Panics
///
/// Fails on an incorrect variant, altered data or acceptance of any prefix or extra byte.
#[test]
fn complete_equipment_envelopes() -> Result<(), Error> {
    for &(source, id, body) in CASES {
        let message = Packet::decode(body, source)?;
        assert_eq!(kind(&message), id);
        assert_eq!(message.encode()?, body);
        coverage::record(body);
        for end in 0..body.len() {
            assert!(
                Packet::decode(&body[..end], source).is_err(),
                "ID {id}, prefix {end}"
            );
        }
        assert!(Packet::decode(&[body, &[0]].concat(), source).is_err());
    }
    Ok(())
}

/// Constructs server replies from the transfer and equipment fields observed in N.
///
/// # Errors
///
/// Propagates rejected fixture bodies or reply construction failures.
///
/// # Panics
///
/// Fails on incorrect direction, instance identity, destination, duration or inventory payload.
#[test]
fn authoritative_replies() -> Result<(), Error> {
    let id = OnlineId(4);
    let owner = Actor::Online(id);
    assert_eq!(
        &empty_hands(id)?,
        include_bytes!("fixtures/equipment/cleared.bin")
    );
    assert!(matches!(
        Packet::decode(include_bytes!("fixtures/equipment/equip.bin"), Client)?,
        Packet::EquipRequest {
            assigned: true,
            primary: Some(ItemId(700))
        }
    ));
    let Packet::Add { target, groups } =
        Packet::decode(include_bytes!("fixtures/equipment/add.bin"), Server)?
    else {
        panic!()
    };
    assert_eq!(target, Container::Inventory(owner));
    assert_eq!(groups.len(), 1);
    let equipped = Packet::Equip {
        player: id,
        primary: Some(groups[0].item),
    };
    assert_eq!(
        equipped.encode()?.as_slice(),
        include_bytes!("fixtures/equipment/equipped.bin")
    );
    let destination = Container::Object {
        square: [1200, 3400, 0],
        object: 2,
        index: 0,
    };
    for (phase, fixture) in [
        (
            Phase::Accepted(100),
            include_bytes!("fixtures/equipment/put-accept.bin"),
        ),
        (
            Phase::Done(100),
            include_bytes!("fixtures/equipment/put-done.bin"),
        ),
    ] {
        let confirmation = Packet::Transfer {
            action: ActionId(7),
            actor: owner,
            phase,
            item: ItemId(700),
            from: Container::Inventory(owner),
            to: destination,
        };
        assert_eq!(confirmation.encode()?.as_slice(), fixture);
    }
    let completed = Packet::TimedResult {
        player: id,
        action: ActionId(7),
        duration: None,
    };
    assert_eq!(
        completed.encode()?.as_slice(),
        include_bytes!("fixtures/equipment/done.bin")
    );
    assert!(matches!(
        Packet::decode(include_bytes!("fixtures/equipment/indefinite.bin"), Server)?,
        Packet::TimedResult {
            duration: Some(-1),
            ..
        }
    ));
    Ok(())
}

/// Rejects invalid claims, wrong directions, excessive counts and unsupported optional data.
///
/// # Panics
///
/// Fails on acceptance of an invalid field or inconsistent locally constructed message.
#[test]
fn reject_invalid_fields() {
    for (source, body, offset, value) in [
        (
            Client,
            include_bytes!("fixtures/equipment/human.bin").as_slice(),
            5,
            255,
        ),
        (
            Client,
            include_bytes!("fixtures/equipment/clothing.bin").as_slice(),
            5,
            255,
        ),
        (
            Client,
            include_bytes!("fixtures/equipment/layers-weapon.bin").as_slice(),
            6,
            2,
        ),
        (
            Client,
            include_bytes!("fixtures/equipment/clear.bin").as_slice(),
            4,
            1,
        ),
        (
            Server,
            include_bytes!("fixtures/equipment/equipped.bin").as_slice(),
            6,
            255,
        ),
        (
            Client,
            include_bytes!("fixtures/equipment/put.bin").as_slice(),
            17,
            1,
        ),
        (
            Client,
            include_bytes!("fixtures/equipment/cancel.bin").as_slice(),
            4,
            2,
        ),
        (
            Client,
            include_bytes!("fixtures/equipment/action.bin").as_slice(),
            4,
            0,
        ),
        (
            Server,
            include_bytes!("fixtures/equipment/add.bin").as_slice(),
            7,
            255,
        ),
        (
            Server,
            include_bytes!("fixtures/equipment/remove.bin").as_slice(),
            7,
            2,
        ),
        (
            Client,
            include_bytes!("fixtures/equipment/fields.bin").as_slice(),
            7,
            1,
        ),
    ] {
        let mut bad = body.to_vec();
        bad[offset] = value;
        assert!(Packet::decode(&bad, source).is_err());
    }
    let mut invalid = include_bytes!("fixtures/equipment/layers-weapon.bin").to_vec();
    invalid[10..14].copy_from_slice(&f32::NAN.to_be_bytes());
    assert!(Packet::decode(&invalid, Client).is_err());
    let mut table = include_bytes!("fixtures/equipment/action.bin").to_vec();
    table[31..35].copy_from_slice(&i32::MAX.to_be_bytes());
    assert!(Packet::decode(&table, Client).is_err());
    assert!(Packet::decode(include_bytes!("fixtures/equipment/add.bin"), Client).is_err());
    assert!(Packet::decode(include_bytes!("fixtures/equipment/cancel.bin"), Server).is_err());
    assert!(Packet::decode(&[0; 16385], Client).is_err());
    assert!(empty_hands(OnlineId(1024)).is_err());
    assert!(
        Packet::Remove {
            target: Container::Inventory(Actor::Primary),
            item: ItemId(700)
        }
        .encode()
        .is_err()
    );
    assert!(
        Packet::EquipRequest {
            assigned: false,
            primary: Some(ItemId(700))
        }
        .encode()
        .is_err()
    );
}
