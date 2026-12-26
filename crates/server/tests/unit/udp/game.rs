//! Bounded tick admission, cancellation, overload and reconnect behavior.
use super::*;
use world::simulation::SessionId;

/// Reconnecting the same account receives its last protection before ID 7.
///
/// # Errors
///
/// Propagates fixture, admission and publication errors.
///
/// # Panics
///
/// Fails if a new generation grants protection after disabling it.
#[test]
fn safety_restore_on_reconnect() -> anyhow::Result<()> {
    use protocol::{
        character::{self, Benefits, Definitions},
        create::CreatePlayer,
    };
    let (game, mut owner) = Game::channel(2);
    let id = PlayerId(81);
    let mut first = game.enter(id, player(1))?;
    assert!(owner.step(STEP));
    assert!(first.poll()?.is_some());
    assert!(first.safety_enabled);
    let mut request = CreatePlayer::decode(include_bytes!(
        "../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    request.worn.clear();
    let mut definitions = Definitions::default();
    definitions
        .professions
        .insert(request.profession.to_owned(), Benefits::default());
    let bytes = character::initial(&request, player(1).position, &definitions)?;
    let inventory = character::Inventory::from_character(&bytes, &definitions)?;
    let _viewer = first
        .publish(
            &game,
            OnlineId(0),
            "Alice",
            &mut Some(inventory.appearance()?),
            &mut Some(inventory),
        )?
        .unwrap();
    assert!(owner.step(STEP));
    owner.hub.dispatch(
        SessionId(1),
        include_bytes!("../../../../protocol/tests/fixtures/cooperative/safety.bin"),
    )?;
    drop(first);
    assert!(owner.step(STEP));
    let mut second = game.enter(id, player(2))?;
    assert!(owner.step(STEP));
    assert!(second.poll()?.is_some());
    assert!(!second.safety_enabled);
    Ok(())
}

/// Counts only published membership and fences a stationary departure under pressure.
///
/// # Errors
///
/// Propagates profile creation, publication, storage or queue failures.
///
/// # Panics
///
/// Fails if the tick loses a clock or includes time before publication.
#[test]
fn survival_hours_checkpoint() -> anyhow::Result<()> {
    use protocol::{character, create::CreatePlayer};
    let (game, mut owner) = Game::channel(2);
    let definitions = crate::test_registry::registry().definitions.clone();
    owner
        .hub
        .restore_cartons(world::furniture::Layout::default(), definitions.clone())?;
    let request = CreatePlayer::decode(include_bytes!(
        "../../../../protocol/tests/fixtures/create-player.bin"
    ))?;
    let bytes = character::initial(&request, player(1).position, &definitions)?;
    let mut inventory = character::Inventory::from_character(&bytes, &definitions)?;
    inventory.set_hours_survived(0.125)?;
    let id = PlayerId(81);
    let mut member = game.enter(id, player(1))?;
    assert!(owner.step(STEP));
    assert!(member.poll()?.is_some());
    let _viewer = member
        .publish(
            &game,
            OnlineId(0),
            "Alice",
            &mut Some(inventory.appearance()?),
            &mut Some(inventory),
        )?
        .unwrap();
    assert!(owner.step(Duration::from_secs(120)));
    assert!(owner.step(Duration::from_secs(225)));
    assert_eq!(
        owner.hub.final_clock(id, SessionId(1)).unwrap().hours,
        1.125
    );
    let (tx, mut rx) = mpsc::channel(1);
    let permit = tx.try_reserve()?;
    let mut fence = member.finish();
    assert!(owner.step(Duration::from_secs(225)));
    owner.flush(&tx, 7)?;
    assert!(fence.try_recv().is_err());
    drop(permit);
    owner.flush(&tx, 7)?;
    fence.try_recv()?;
    let Work::Positions {
        survival,
        positions,
        ..
    } = rx.try_recv()?
    else {
        panic!("missing departure")
    };
    assert!(positions.is_empty());
    assert_eq!(survival[&id].hours, 2.125);
    assert_eq!(survival.len(), 1);
    Ok(())
}

/// Resumes an idle saved calendar, preserving the last partial interval on departure.
///
/// # Errors
///
/// Propagates storage, channel or membership failures.
///
/// # Panics
///
/// Fails on offline drift, a missing stationary checkpoint or a lost saturated write.
#[test]
fn calendar_checkpoint_without_motion() -> anyhow::Result<()> {
    let mut db = rusqlite::Connection::open_in_memory()?;
    let reset = crate::bootstrap::restore(&db)?.reset_id;
    let epoch = Duration::from_secs(5_400);
    crate::udp::calendar::Calendar::load(&db, reset)?;
    let tx = db.transaction()?;
    crate::udp::calendar::save(&tx, reset, epoch)?;
    tx.commit()?;
    let (game, mut owner) = Game::channel(1);
    owner.calendar = crate::udp::calendar::Calendar::load(&db, reset)?;
    let (jobs, mut pending) = mpsc::channel(1);
    assert!(owner.step(Duration::from_secs(120)));
    owner.flush(&jobs, reset)?;
    assert!(pending.is_empty());
    let mut member = game.enter(PlayerId(7), player(1))?;
    assert!(owner.step(STEP));
    assert_eq!(member.poll()?, Some(epoch));
    let active = Duration::from_secs(30);
    assert!(owner.step(active));
    let block = jobs.try_reserve()?;
    owner.flush(&jobs, reset)?;
    assert_eq!(owner.calendar.queued, epoch);
    drop(block);
    owner.flush(&jobs, reset)?;
    let Work::Positions {
        elapsed, positions, ..
    } = pending.try_recv()?
    else {
        panic!()
    };
    assert_eq!(elapsed, epoch + active);
    assert!(positions.is_empty());
    drop(member);
    assert!(owner.step(STEP));
    owner.flush(&jobs, reset)?;
    let Work::Positions { elapsed, .. } = pending.try_recv()? else {
        panic!()
    };
    assert_eq!(elapsed, epoch + active + STEP);
    assert!(owner.step(active));
    owner.flush(&jobs, reset)?;
    assert!(pending.is_empty());
    Ok(())
}

/// Checks ten game minutes at speed sixteen, including a late tick and an empty world.
///
/// # Panics
///
/// Fails if the lighting cadence follows the clock broadcast or duplicates a snapshot.
#[test]
fn lighting_boundary() {
    let before = Duration::from_millis(37_499);
    let boundary = Duration::from_millis(37_500);
    assert!(!climate_due(Duration::ZERO, before));
    assert!(climate_due(before, boundary));
    assert!(!climate_due(boundary, boundary));
    assert!(!climate_due(boundary, Duration::from_secs(40)));
    assert!(climate_due(boundary, Duration::from_secs(115)));
}

/// Refuses optional refresh work that would consume a vacant slot's admission.
///
/// # Errors
///
/// Propagates an unexpected capacity, delivery or membership failure.
///
/// # Panics
///
/// Fails if a refresh burst excludes the next eligible player.
#[test]
fn admission_during_refresh_burst() -> Result<(), SessionError> {
    let (game, mut owner) = Game::channel(2);
    let mut first = game.enter(PlayerId(1), player(1))?;
    assert!(owner.step(STEP));
    assert!(first.poll()?.is_some());
    for _ in 0..4 {
        game.refresh(SessionId(1), SessionId(9))?;
    }
    let mut second = game.enter(PlayerId(2), player(2))?;
    assert!(owner.step(STEP));
    assert!(second.poll()?.is_some());
    Ok(())
}

/// A pending final sample survives teardown and database queue congestion.
///
/// # Errors
///
/// Propagates an admission, queue or checkpoint failure.
///
/// # Panics
///
/// Fails if the last accepted tile is lost or saving can race a new profile.
#[test]
fn move_and_disconnect_before_tick() -> anyhow::Result<()> {
    let (game, mut owner) = Game::channel(1);
    let id = PlayerId(81);
    let mut member = game.enter(id, player(1))?;
    assert!(owner.step(STEP));
    assert!(member.poll()?.is_some());
    member.report([11.0, 11.5, 0.0]);
    member.submit(&game)?;
    member.report([11.5, 11.5, 0.0]);
    let mut fence = member.finish();
    drop(member);
    assert!(owner.step(STEP));
    assert_eq!(owner.simulation.position(id, SessionId(1)), None);
    let (tx, mut rx) = mpsc::channel(1);
    let occupied = tx.try_reserve().unwrap();
    owner.flush(&tx, 7)?;
    assert!(fence.try_recv().is_err());
    drop(occupied);
    owner.flush(&tx, 7)?;
    fence.try_recv()?;
    let Work::Positions {
        reset_id,
        positions,
        elapsed,
        survival,
        sedan: None,
    } = rx.try_recv()?
    else {
        panic!()
    };
    assert_eq!(reset_id, 7);
    assert!(survival.is_empty());
    assert_eq!(elapsed, STEP);
    assert_eq!(positions[&id], [11.5, 11.5, 0.0]);
    assert!(rx.is_empty());
    Ok(())
}

/// Periodic checkpoints contain only the last accepted change per account.
///
/// # Errors
///
/// Propagates an admission, queue or checkpoint failure.
///
/// # Panics
///
/// Fails if unchanged or rejected reports write a row, or a change is lost.
#[test]
fn periodic_checkpoint_coalesces_motion() -> anyhow::Result<()> {
    let (game, mut owner) = Game::channel(2);
    let (tx, mut rx) = mpsc::channel(1);
    let id = PlayerId(81);
    let mut member = game.enter(id, player(1))?;
    assert!(owner.step(STEP));
    assert!(member.poll()?.is_some());
    for x in [11.0, 11.5, 400.0] {
        member.report([x, 11.5, 0.0]);
        member.submit(&game)?;
        assert!(owner.step(STEP));
        owner.flush(&tx, 7)?;
        assert!(rx.is_empty());
    }
    assert!(owner.step(SAVE_INTERVAL - STEP * 4));
    owner.flush(&tx, 7)?;
    let Work::Positions { positions, .. } = rx.try_recv()? else {
        panic!()
    };
    assert_eq!(positions.len(), 1);
    assert_eq!(positions[&id], [11.5, 11.5, 0.0]);
    member.report([11.5, 11.5, 0.0]);
    member.submit(&game)?;
    assert!(owner.step(SAVE_INTERVAL));
    owner.flush(&tx, 7)?;
    assert!(rx.is_empty());
    Ok(())
}

/// Constructs an authoritative player using `generation` as its connection ID.
fn player(generation: u64) -> Player {
    Player {
        session: SessionId(generation),
        position: [10.5, 11.5, 0.0],
        width: 13,
    }
}

/// Closing the whole listener must drain a final movement before the worker exits.
///
/// # Errors
///
/// Propagates queue, admission, timer or worker handoff failures.
///
/// # Panics
///
/// Fails if shutdown loses a pending movement or a sender survives the final drain.
#[tokio::test]
async fn shutdown_drains_last_position() -> anyhow::Result<()> {
    let (game, mut owner) = Game::channel(1);
    let (tx, mut rx) = mpsc::channel(1);
    let id = PlayerId(81);
    let mut member = game.enter(id, player(1))?;
    assert!(owner.step(STEP));
    assert!(member.poll()?.is_some());
    member.report([11.25, 11.5, 0.0]);
    drop(member);
    drop(game);
    tokio::time::timeout(Duration::from_secs(2), owner.run(tx, 7)).await??;
    let Work::Positions { positions, .. } = rx.try_recv()? else {
        panic!()
    };
    assert_eq!(positions[&id], [11.25, 11.5, 0.0]);
    assert!(rx.recv().await.is_none());
    Ok(())
}

/// Processes 2048 memberships in bounded batches without polling all players per tick.
///
/// # Errors
///
/// Propagates an unexpected admission or channel failure.
///
/// # Panics
///
/// Fails on unbounded work, late admission, exhausted leave capacity or leaked senders.
#[test]
fn bounded_churn() -> Result<(), SessionError> {
    let (game, mut owner) = Game::channel(2048);
    let mut members = Vec::new();
    for id in 1..=2048 {
        members.push(game.enter(PlayerId(id), player(id.cast_unsigned()))?);
    }
    assert!(matches!(
        game.enter(PlayerId(2049), player(2049)),
        Err(SessionError::Limit)
    ));
    assert!(owner.step(STEP));
    assert_eq!(members[0].poll()?, Some(Duration::ZERO));
    assert_eq!(members[COMMAND_BUDGET].poll()?, None);
    for _ in 1..8 {
        assert!(owner.step(STEP));
    }
    assert_eq!(members[2047].poll()?, Some(STEP * 7));
    drop(members);
    drop(game);
    for _ in 0..8 {
        assert!(owner.step(STEP));
    }
    assert!(!owner.step(STEP));
    Ok(())
}

/// Dropping pending and active peers must not prevent a subsequent join.
///
/// # Errors
///
/// Propagates unexpected queue or admission failures.
///
/// # Panics
///
/// Fails on stale ownership or a clock advancing in an empty world.
#[test]
fn release_on_drop() -> Result<(), SessionError> {
    let (game, mut owner) = Game::channel(2);
    let id = PlayerId(81);
    drop(game.enter(id, player(1))?);
    let mut active = game.enter(id, player(2))?;
    assert!(owner.step(STEP));
    assert_eq!(active.poll()?, Some(Duration::ZERO));
    let mut duplicate = game.enter(id, player(3))?;
    assert!(owner.step(STEP));
    assert!(duplicate.poll().is_err());
    drop(duplicate);
    drop(active);
    assert!(owner.step(STEP));
    let mut next = game.enter(id, player(4))?;
    assert!(owner.step(STEP));
    assert_eq!(next.poll()?, Some(STEP * 2));
    Ok(())
}

/// Both delivery modes and the final leave sample use the same physical path check.
///
/// # Errors
///
/// Propagates admission, movement decoding, submission or departure errors.
///
/// # Panics
///
/// Fails if a blocked or stale report reaches persistence or consumes the next valid walk.
#[test]
fn wall_stops_tick_and_departure() -> anyhow::Result<()> {
    let (game, mut owner) = Game::channel(2);
    owner.restore_windows(Default::default());
    let id = PlayerId(81);
    let start = [10768.5, 10265.5, 0.];
    let mut member = game.enter(
        id,
        Player {
            position: start,
            ..player(1)
        },
    )?;
    assert!(owner.step(STEP));
    assert!(member.poll()?.is_some());
    let mut body = *include_bytes!("../../../../protocol/tests/fixtures/movement-walk.bin");
    body[6..10].copy_from_slice(&10768.5_f32.to_be_bytes());
    body[10..14].copy_from_slice(&10263.5_f32.to_be_bytes());
    body[14..18].copy_from_slice(&0_f32.to_be_bytes());
    let blocked = movement::Motion::decode(&body)?;
    body[2] = 14;
    for report in [blocked, movement::Motion::decode_unreliable(&body)?] {
        member.animate(report);
        member.submit(&game)?;
        assert!(owner.step(STEP));
        assert_eq!(owner.simulation.position(id, SessionId(1)), Some(start));
        assert!(owner.dirty.is_empty());
    }
    let accepted = [10768.5, 10264.5, 0.];
    member.report(accepted);
    member.submit(&game)?;
    assert!(owner.step(STEP));
    assert_eq!(owner.dirty.get(&id), Some(&accepted));
    member.animate(blocked);
    let _fence = member.finish();
    drop(member);
    assert!(owner.step(STEP));
    assert_eq!(owner.dirty.get(&id), Some(&accepted));
    assert_eq!(owner.simulation.position(id, SessionId(1)), None);
    Ok(())
}
