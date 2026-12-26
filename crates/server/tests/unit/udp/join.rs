//! Inventory authorization at editor submission and world entry.
use super::*;
use crate::{bootstrap, settings::Settings};
use rusqlite::Connection;

/// Substitutes `job` and `traits` into the A670 design for synthetic rule tests.
///
/// The descriptor also asks for ten levels of Aiming to test server authority.
///
/// # Panics
///
/// Fails if a test string or trait count exceeds a signed short.
fn design(job: &str, traits: &[&str]) -> Vec<u8> {
    let fixture = include_bytes!("../../../../protocol/tests/fixtures/create-player.bin");
    let mut body = fixture[..51].to_vec();
    body.extend(i16::try_from(job.len()).unwrap().to_be_bytes());
    body.extend(job.as_bytes());
    body.extend(0i32.to_be_bytes());
    body.extend(1i32.to_be_bytes());
    body.extend(b"\0\x06Aiming");
    body.extend(10i32.to_be_bytes());
    body.extend(&fixture[76..608]);
    body.extend(i16::try_from(traits.len()).unwrap().to_be_bytes());
    for name in traits {
        body.extend(i16::try_from(name.len()).unwrap().to_be_bytes());
        body.extend(name.as_bytes());
    }
    body
}

/// Exercises all profession definitions through creation and verified re-entry.
///
/// # Errors
///
/// Propagates catalog, save and admission errors.
///
/// # Panics
///
/// Fails on a missing profession, lost grant or unauthorized Aiming bonus.
#[test]
fn editor_professions() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let content =
        bootstrap::prepare(&Settings::default(), &db, crate::test_registry::registry())?.content;
    assert_eq!(content.definitions.professions.len(), 25);
    assert_eq!(content.definitions.traits.len(), 97);
    for job in content.definitions.professions.keys() {
        let mut traits = vec!["base:deaf"];
        match job.as_str() {
            "base:burgerflipper" | "base:chef" => traits.push("base:cook2"),
            "base:burglar" => traits.push("base:burglar"),
            "base:fitnessinstructor" => traits.push("base:nutritionist2"),
            "base:lumberjack" => traits.push("base:axeman"),
            "base:mechanics" => traits.push("base:mechanics2"),
            "base:nurse" | "base:securityguard" => traits.push("base:nightowl"),
            "base:parkranger" => traits.push("base:herbalist_prof"),
            "base:repairman" => traits.push("base:inventive_prof"),
            "base:smither" => traits.push("base:blacksmith2"),
            "base:veteran" => traits.push("base:desensitized"),
            _ => {}
        }
        let (position, save) = create(&design(job, &traits), &content)?;
        assert!(!save.windows(10).any(|s| s == b"Aiming\0\0\0\x0a"));
        let mut join = Join::default();
        join.prepare(position, &save, &content)?;
        assert_eq!(join.inventory.unwrap().to_character()?, save);
    }
    Ok(())
}

/// Checks point costs, conflicts, grant-only traits and multiplayer restrictions.
///
/// # Errors
///
/// Propagates setup and structural decoding errors.
///
/// # Panics
///
/// Fails if a malformed choice passes admission or an exact budget is rejected.
#[test]
fn editor_rejects_ineligible_designs() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let content =
        bootstrap::prepare(&Settings::default(), &db, crate::test_registry::registry())?.content;
    let unemployed = "base:unemployed";
    for (job, traits) in [
        ("base:missing", &[][..]),
        ("base:doctor", &["base:brave"]),
        ("base:lumberjack", &[]),
        ("base:chef", &["base:deaf", "base:cook2", "base:cook"]),
        ("base:burglar", &["base:burglar"]),
        (unemployed, &["base:fake"]),
        (unemployed, &["base:strong"]),
        (unemployed, &["base:axeman"]),
        (unemployed, &["base:insomniac"]),
        (unemployed, &["base:needslesssleep"]),
        (unemployed, &["base:needsmoresleep"]),
        (unemployed, &["base:weightgain"]),
        (unemployed, &["base:overweight"]),
        (unemployed, &["base:fit", "base:out of shape"]),
        (
            unemployed,
            &["base:weightgain", "base:overweight", "base:fit"],
        ),
    ] {
        let body = design(job, traits);
        let request = CreatePlayer::decode(&body)?;
        assert_eq!(request.traits, traits);
        assert!(create(&body, &content).is_err(), "{job} {traits:?}");
    }
    let exact = design(unemployed, &["base:strong", "base:slowreader"]);
    create(&exact, &content)?;

    // A structurally consistent save with an unearned grant must also fail.
    let forged = design(unemployed, &["base:axeman"]);
    let request = CreatePlayer::decode(&forged)?;
    let position = [1.5, 1.5, 0.0];
    let save = character::initial(&request, position, &content.definitions)?;
    let mut join = Join::default();
    assert!(join.prepare(position, &save, &content).is_err());
    assert!(join.inventory.is_none() && join.appearance.is_none());
    Ok(())
}

/// Persists combined profession and trait effects through SQLite and slot zero.
///
/// # Errors
///
/// Propagates fixture, player storage and recovery errors.
///
/// # Panics
///
/// Fails on an incorrect boost cap, XP total, weight, recipe or restored save.
#[test]
fn editor_persists_benefits() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
         INSERT INTO players VALUES(1,'Survivor');",
    )?;
    crate::profiles::initialize(&db)?;
    let content =
        bootstrap::prepare(&Settings::default(), &db, crate::test_registry::registry())?.content;
    let body = design(
        "base:doctor",
        &[
            "base:overweight",
            "base:weightgain",
            "base:cook",
            "base:slowreader",
        ],
    );
    let (position, save) = create(&body, &content)?;
    let has = |needle: &[u8]| save.windows(needle.len()).any(|window| window == needle);
    assert!(has(b"Doctor\0\0\0\x03"));
    assert!(has(b"Doctor\0\0\0\x06"));
    assert!(has(&[b"Doctor".as_slice(), &5775f32.to_be_bytes()].concat()));
    assert!(has(b"Fitness\0\0\0\x04"));
    assert!(has(
        &[b"Fitness".as_slice(), &19500f32.to_be_bytes()].concat()
    ));
    assert!(has(&95f32.to_be_bytes()));
    assert!(has(b"Cooking\0\0\0\x02"));
    assert!(has(b"MakeCakeBatter"));

    let mut join = Join::default();
    join.prepare(position, &save, &content)?;
    let inventory = join.inventory.unwrap();
    let query = |create| {
        let (result, mut answer) = oneshot::channel();
        Job {
            player: PlayerId(1),
            reset_id: content.reset_id,
            create,
            result,
        }
        .run(&db);
        answer.try_recv().unwrap()
    };
    let new = NewPlayer::new(position, save.clone(), &inventory);
    assert!(matches!(query(Some(new)), Answer::Created(_)));
    crate::profiles::restore_inventory(&db, content.reset_id, &content.definitions)?;
    let Answer::Profile {
        packet,
        present: true,
    } = query(None)
    else {
        panic!("missing profile")
    };
    let Reply::Present {
        position,
        character,
        ..
    } = Reply::decode(&packet)?
    else {
        panic!("missing survivor")
    };
    assert_eq!(character, save);
    let mut returning = Join::default();
    returning.prepare(position, character, &content)?;
    assert_eq!(returning.inventory.unwrap().to_character()?, save);
    Ok(())
}

/// Restores a Strength-dependent carry limit before any further injury.
///
/// # Errors
///
/// Propagates setup, profile and owner snapshot failures.
///
/// # Panics
///
/// Fails if the saved Strength six character starts at the client's default limit.
#[test]
fn owner_carry_on_entry() -> anyhow::Result<()> {
    use protocol::vitals::{Snapshot, State};
    let db = Connection::open_in_memory()?;
    let content =
        bootstrap::prepare(&Settings::default(), &db, crate::test_registry::registry())?.content;
    let (position, save) = create(
        &design("base:fireofficer", &["base:out of shape"]),
        &content,
    )?;
    let mut join = Join::default();
    join.prepare(position, &save, &content)?;
    let player = OnlineId(4);
    let messages = join.status.take().unwrap().messages(player)?;
    let mut body = messages
        .iter()
        .filter(|(channel, _)| *channel == Channel(10));
    let report = Snapshot::decode(&body.next().expect("missing carry update").1)?;
    assert!(body.next().is_none());
    assert_eq!(report.player, player);
    let State::Damage(damage) = report.state else {
        panic!("missing body")
    };
    assert_eq!(damage.max_weight, 14);
    Ok(())
}

/// Projects saved health, XP and medication after validating a living primary slot.
///
/// # Errors
///
/// Propagates setup, valid save restoration and owner snapshot decoding errors.
///
/// # Panics
///
/// Fails on an incorrect body-part index, lost health, forged skill, medication
/// mismatch or wrong channel.
#[test]
fn owner_vitals() -> anyhow::Result<()> {
    use protocol::vitals::{Snapshot, State};
    let db = Connection::open_in_memory()?;
    let content =
        bootstrap::prepare(&Settings::default(), &db, crate::test_registry::registry())?.content;
    let body = design("base:fireofficer", &["base:out of shape"]);
    let (position, mut save) = create(&body, &content)?;
    let anchor = [0, 0, 0, 50, 0, 0xbf, 0x80, 0, 0];
    let start = save
        .windows(anchor.len())
        .position(|w| w == anchor)
        .unwrap()
        + anchor.len()
        + 24 * 4
        + 8;
    let neck = start + 9 * 93;
    save[neck..neck + 4].copy_from_slice(&90f32.to_be_bytes());
    let mut join = Join::default();
    join.prepare(position, &save, &content)?;
    let player = OnlineId(4);
    let [
        (body_channel, body),
        (health_channel, health),
        (xp_channel, xp),
        (effects_channel, effects),
    ] = join.status.take().unwrap().messages(player)?;
    assert_eq!(body_channel, Channel(10));
    assert_eq!(Snapshot::decode(&body)?.player, player);
    assert_eq!((health_channel, xp_channel), (Channel(14), Channel(11)));
    assert_eq!(effects_channel, Channel(13));
    assert_eq!(
        effects,
        include_bytes!("../../../../protocol/tests/fixtures/vitals/171-n33.bin")
    );
    let health = Snapshot::decode(&health)?;
    let xp = Snapshot::decode(&xp)?;
    assert_eq!((health.player, xp.player), (player, player));
    let mut parts = [100.0; 17];
    parts[9] = 90.0;
    assert_eq!(health.state, State::Health(parts));
    assert_eq!(overall_health(parts), 93.0);
    let State::Xp(xp) = xp.state else {
        panic!("missing XP")
    };
    assert_eq!(xp.traits, ["base:out of shape"]);
    assert!(xp.levels.contains(&("Fitness".to_owned(), 4)));
    assert!(xp.levels.contains(&("Strength".to_owned(), 6)));
    assert!(!xp.levels.iter().any(|(name, _)| name == "Aiming"));
    let mut inventory = join.inventory.unwrap();
    assert_eq!(inventory.to_character()?, save);
    let first = inventory.ids().next().unwrap();
    assert!(inventory.set_worn(first, false)?);
    let persisted = inventory.to_character()?;
    assert_eq!(
        character::Inventory::from_character(&persisted, &content.definitions)?.health(),
        parts
    );
    for bad in [101.0f32, -0.5, f32::NAN, f32::INFINITY] {
        save[neck..neck + 4].copy_from_slice(&bad.to_be_bytes());
        assert!(Join::default().prepare(position, &save, &content).is_err());
    }
    for n in 0..17 {
        let offset = start + n * 93;
        save[offset..offset + 4].copy_from_slice(&0f32.to_be_bytes());
    }
    assert!(Join::default().prepare(position, &save, &content).is_err());
    Ok(())
}

/// Rejects unsupported medication before any owner snapshot can be emitted.
///
/// # Errors
///
/// Propagates catalog, profile construction and clean admission failures.
///
/// # Panics
///
/// Fails if the saved effect block is absent or ambiguous, a modified
/// medication is silently cleared or the snapshot uses a different owner.
#[test]
fn owner_medication_history() -> anyhow::Result<()> {
    use protocol::vitals::Snapshot;
    let db = Connection::open_in_memory()?;
    let content =
        bootstrap::prepare(&Settings::default(), &db, crate::test_registry::registry())?.content;
    let (position, save) = create(&design("base:unemployed", &[]), &content)?;
    let mut entry = Join::default();
    entry.prepare(position, &save, &content)?;
    let owner = OnlineId(24);
    let [_, _, _, (_, body)] = entry.status.take().unwrap().messages(owner)?;
    assert_eq!(Snapshot::decode(&body)?.player, owner);
    assert_eq!(entry.inventory.unwrap().to_character()?, save);

    // Both empty hand indices and the fire flag precede the eight floats.
    let mut block = vec![255; 8];
    block.push(0);
    for value in [0.0_f32, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0] {
        block.extend(value.to_be_bytes());
    }
    let mut offsets = save
        .windows(block.len())
        .enumerate()
        .filter_map(|(offset, window)| (window == block).then_some(offset + 9));
    let start = offsets.next().unwrap();
    assert!(offsets.next().is_none());
    for field in [0, 2, 4, 6] {
        let mut active = save.clone();
        let offset = start + 4 * field;
        active[offset..offset + 4].copy_from_slice(&12.0_f32.to_be_bytes());
        let mut join = Join::default();
        assert!(join.prepare(position, &active, &content).is_err());
        assert!(join.status.is_none());
    }
    Ok(())
}

/// Checks per-generation input limits before the tick receives a report.
///
/// # Panics
///
/// Fails if excess reports take another queue slot, postpone the diagnostic
/// deadline, block cancellation after draining or throttle a different session.
#[test]
fn report_ingress() {
    let mut join = Join::default();
    let mut report = vec![0; 7 + 32 * 230 + 8];
    report[..3].copy_from_slice(&[0x86, 0, 18]);
    join.queue_action(&report);
    assert_eq!(join.actions.pop_front().unwrap(), report);
    report.push(0);
    join.queue_action(&report);
    report[2] = 17;
    join.queue_action(&report[..2401]);
    assert!(join.actions.is_empty());
    for _ in 3..32 {
        join.queue_action(&[0x86, 0, 16]);
        assert!(join.actions.pop_front().is_some());
    }
    join.queue_action(&[0x86, 0, 183]);
    let warning = join.report_warning.unwrap();
    join.queue_action(&[0x86, 0, 113]);
    assert_eq!(join.report_warning, Some(warning));
    assert!(join.actions.is_empty());
    join.queue_action(&[0x86, 0, 121, 1, 0, 0, 0]);
    assert_eq!(join.actions.len(), 1);
    let mut other = Join::default();
    other.queue_action(&[0x86, 0, 113]);
    assert_eq!(other.actions.len(), 1);
}

/// Player actions cannot consume a queue slot before the world entry receipt.
///
/// # Errors
///
/// Propagates an unexpected disconnect while discarding early requests.
///
/// # Panics
///
/// Fails on an early action or an accidental change to the startup roster path.
#[test]
fn early_game_requests() -> anyhow::Result<()> {
    let mut join = Join {
        stage: Stage::Done,
        ..Join::default()
    };
    for id in [16, 17, 18, 19, 113, 120, 122, 183] {
        join.receive(&[0x86, 0, id, 0, 0, 0])?;
    }
    assert!(join.actions.is_empty());
    assert!(join.inbox.is_empty());
    join.receive(&[0x86, 0, 187])?;
    assert_eq!(join.actions.len(), 1);
    Ok(())
}

/// Client-supplied door health and mod tables cannot enter the queue before confirmation.
///
/// # Errors
///
/// Propagates an unexpected disconnect on ignored client reports.
///
/// # Panics
///
/// Fails if a report is staged for the tick or loading path.
#[test]
fn object_claims_are_not_actions() -> anyhow::Result<()> {
    let mut join = Join {
        stage: Stage::Done,
        ..Join::default()
    };
    for body in [
        include_bytes!("../../../../protocol/tests/fixtures/services/197-v721.bin").as_slice(),
        include_bytes!("../../../../protocol/tests/fixtures/services/199-v54.bin").as_slice(),
    ] {
        join.receive(body)?;
    }
    assert!(join.actions.is_empty() && join.inbox.is_empty());
    Ok(())
}

/// Admits only bounded player hotbar candidates after world entry confirmation.
///
/// # Errors
///
/// Propagates an unexpected disconnect or unavailable simulation queue.
///
/// # Panics
///
/// Fails on an object, table wipe or unsupported length reaching the tick.
#[test]
fn hotbar_queue() -> anyhow::Result<()> {
    use crate::udp::game::Game;
    use world::simulation::{Player, SessionId};
    let (game, _owner) = Game::channel(1);
    let membership = game.enter(
        PlayerId(1),
        Player {
            session: SessionId(1),
            position: [10.5, 11.5, 0.0],
            width: 13,
        },
    )?;
    let mut join = Join {
        stage: Stage::Done,
        entry: Entry::InWorld {
            membership,
            visit: None,
        },
        ..Join::default()
    };
    let body = include_bytes!("../../../../protocol/tests/fixtures/services/199-v54.bin");
    let mut invalid = *body;
    invalid[3] = 1;
    join.receive(&invalid)?;
    invalid[3] = 2;
    invalid[6] = 0;
    join.receive(&invalid)?;
    join.receive(&body[..189])?;
    join.receive(&[0x86, 0, 199, 2, 0, 0, 0])?;
    assert!(join.actions.is_empty() && join.inbox.is_empty());
    join.receive(body)?;
    assert_eq!(join.actions.pop_front().as_deref(), Some(body.as_slice()));
    Ok(())
}

/// A pair of valid door reports cannot authorize a toggle in either order.
///
/// # Errors
///
/// Propagates an unexpected disconnect on valid or malformed reports.
///
/// # Panics
///
/// Fails if any report, duplicate or truncated suffix enters either queue.
#[test]
fn solo_door_reports_are_declined() -> anyhow::Result<()> {
    let open = include_bytes!("../../../../protocol/tests/fixtures/services/197-solo-375-open.bin");
    let closed =
        include_bytes!("../../../../protocol/tests/fixtures/services/197-solo-375-closed.bin");
    for [first, second] in [[open, closed], [closed, open]] {
        let mut join = Join {
            stage: Stage::Done,
            ..Join::default()
        };
        for body in [first.as_slice(), second, first, &second[..30]] {
            join.receive(body)?;
            assert!(join.actions.is_empty() && join.inbox.is_empty());
        }
    }
    Ok(())
}

/// Keeps the registered schoolbag out of both ordinary and forged outfits.
///
/// # Errors
///
/// Propagates world setup, character generation and structural decoding failures.
///
/// # Panics
///
/// Fails if the server grants a bag automatically or through a forged editor request.
#[test]
fn schoolbag_is_not_an_editor_garment() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let content =
        bootstrap::prepare(&Settings::default(), &db, crate::test_registry::registry())?.content;
    let mut body = include_bytes!("../../../../protocol/tests/fixtures/create-player.bin").to_vec();
    let (_, bytes) = create(&body, &content)?;
    let inventory = character::Inventory::from_character(&bytes, &content.definitions)?;
    assert_eq!(inventory.ids().count(), 5);
    assert!(!inventory.items().iter().any(character::Clothing::is_bag));

    let belt = b"base:belt\x00\x05Belt2";
    let start = body
        .windows(belt.len())
        .position(|pair| pair == belt)
        .unwrap();
    body.splice(
        start..start + belt.len(),
        b"base:back\x00\x0dBag_Schoolbag".iter().copied(),
    );
    let item = &CreatePlayer::decode(&body)?.worn[0];
    assert_eq!((item.kind, item.location), ("Bag_Schoolbag", "base:back"));
    assert!(matches!(
        create(&body, &content),
        Err(SessionError::Unexpected)
    ));
    Ok(())
}

/// Preserves valid stationary interest during admission without allowing mutations.
///
/// # Errors
///
/// Propagates a premature session failure.
///
/// # Panics
///
/// Fails if malformed or duplicate pre-entry requests can displace the query.
#[test]
fn initial_container_interest() -> anyhow::Result<()> {
    let mut join = Join {
        stage: Stage::Done,
        ..Join::default()
    };
    let request = include_bytes!("../../../../protocol/tests/fixtures/equipment/station-v202.bin");
    join.receive(&request[..18])?;
    join.receive(request)?;
    join.receive(request)?;
    assert_eq!(join.actions.len(), 1);
    assert_eq!(join.actions[0], request);
    Ok(())
}
