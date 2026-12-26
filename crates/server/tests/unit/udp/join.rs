//! Inventory authorization at editor submission and world entry.
use super::*;
use crate::{bootstrap, settings::Settings};
use rusqlite::Connection;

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

/// Client-supplied door health and mod tables do not enter the action queue.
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
