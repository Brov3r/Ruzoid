//! Deterministic measurement checks and an opt-in dense motion benchmark.

use super::super::{Game, OnlineId, Player, PlayerId, SessionId};
use super::*;
use protocol::{
    character::{self, Benefits, Definitions, Inventory},
    create::CreatePlayer,
    movement::Motion,
};
use std::{io::Write, time::Instant};

/// Checks nearest ranks, window reset, saturation counts and completion deadlines.
///
/// # Panics
///
/// Fails if a summary arrives early, includes a previous window or confuses scheduler lag with work.
#[test]
fn tick_measurements_are_separate_and_bounded() {
    let mut window = Window::new();
    let full = Queues {
        commands: 5,
        actions: 3,
        worker: 2,
        commands_full: true,
        actions_full: true,
        worker_full: true,
    };
    let empty = Queues::default();
    for i in (2..=SAMPLES).rev() {
        assert!(
            window
                .record(
                    Duration::from_micros(u64::try_from(i).unwrap()),
                    Duration::ZERO,
                    full,
                    empty
                )
                .is_none()
        );
    }
    let first = window
        .record(Duration::from_micros(1), STEP, full, full)
        .unwrap();
    assert_eq!((first.p95_us, first.p99_us, first.peak_us), (570, 594, 600));
    assert_eq!(
        (first.over_budget, first.late, first.wake_lag_us),
        (0, 1, 50_000)
    );
    assert_eq!(
        (first.commands_peak, first.actions_peak, first.worker_peak),
        (5, 3, 2)
    );
    assert_eq!(
        (first.commands_full, first.actions_full, first.worker_full),
        (SAMPLES, SAMPLES, SAMPLES)
    );
    assert_eq!((first.commands_pending, first.actions_pending), (1, 1));
    for _ in 1..SAMPLES {
        assert!(window.record(STEP, Duration::ZERO, empty, empty).is_none());
    }
    let second = window
        .record(STEP + Duration::from_nanos(1), Duration::ZERO, empty, empty)
        .unwrap();
    assert_eq!((second.p95_us, second.p99_us), (50_000, 50_000));
    assert_eq!(
        (second.over_budget, second.late, second.wake_lag_us),
        (1, 1, 0)
    );
    assert_eq!(
        (
            second.commands_peak,
            second.actions_pending,
            second.worker_full
        ),
        (0, 0, 0)
    );
}

/// Checks that queue observation neither steals an admission permit nor treats a reservation as a message.
///
/// # Errors
///
/// Propagates an unexpected admission, checkpoint or channel error.
///
/// # Panics
///
/// Fails on lost movement, incorrect occupancy or advancing after shutdown.
#[test]
fn tick_queue_sampling_preserves_reservations() -> anyhow::Result<()> {
    let (game, mut owner) = Game::channel(1);
    let (jobs, _rx) = mpsc::channel(1);
    let permit = jobs.try_reserve()?;
    let mut member = game.enter(
        PlayerId(1),
        Player {
            session: SessionId(1),
            position: [1.0, 1.0, 0.0],
            width: 13,
        },
    )?;
    let before = Queues::read(&owner, &jobs);
    assert!(before.commands_full && before.worker_full);
    assert_eq!((before.commands, before.worker), (1, 1));
    assert!(owner.tick(STEP, &jobs, 0)?);
    assert!(member.poll()?.is_some());
    drop(permit);
    let after = Queues::read(&owner, &jobs);
    assert!(!after.commands_full && !after.worker_full);
    assert_eq!((after.commands, after.worker), (0, 0));
    drop(member);
    drop(game);
    assert!(!owner.tick(STEP, &jobs, 0)?);
    Ok(())
}

/// Prepares a sanitized walking observation with synthetic tile `position`.
///
/// # Errors
///
/// Propagates invalid movement fields.
fn motion(position: [f32; 3]) -> anyhow::Result<Motion> {
    let mut bytes = *include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/movement-walk.bin"
    ));
    for (field, value) in bytes[6..18].as_chunks_mut::<4>().0.iter_mut().zip(position) {
        field.copy_from_slice(&value.to_be_bytes());
    }
    Ok(Motion::decode(&bytes)?)
}

/// Runs a dense `count` of published observers with one decoded move per tick.
///
/// # Errors
///
/// Propagates admission, fixture, movement, checkpoint or channel errors.
///
/// # Panics
///
/// Fails if the tick loses a command, fails to publish a member or drops a checkpoint.
fn dense(count: u16) -> anyhow::Result<Summary> {
    let (game, mut owner) = Game::channel(usize::from(count));
    let (jobs, mut rx) = mpsc::channel(4);
    let mut members = Vec::new();
    let mut views = Vec::new();
    let mut request = CreatePlayer::decode(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../protocol/tests/fixtures/create-player.bin"
    )))?;
    request.worn.clear();
    let mut definitions = Definitions::default();
    definitions
        .professions
        .insert(request.profession.to_owned(), Benefits::default());
    for i in 0..count {
        let x = 1200.5 + f32::from(i % 16);
        let y = 3400.5 + f32::from(i / 16);
        let position = [x, y, 0.0];
        let player = Player {
            session: SessionId(u64::from(i) + 1),
            position,
            width: 13,
        };
        let member = game.enter(PlayerId(i64::from(i) + 1), player)?;
        let bytes = character::initial(&request, position, &definitions)?;
        let inventory = Inventory::from_character(&bytes, &definitions)?;
        members.push((
            member,
            Some(inventory),
            [motion([x + 0.125, y, 0.0])?, motion(position)?],
        ));
    }
    assert!(owner.tick(STEP, &jobs, 17)?);
    for (i, (member, inventory, _)) in members.iter_mut().enumerate() {
        assert!(member.poll()?.is_some());
        let id = OnlineId(i16::try_from(i * 4)?);
        let mut appearance = Some(inventory.as_ref().unwrap().appearance()?);
        views.push(
            member
                .publish(
                    &game,
                    id,
                    &format!("Observer{i}"),
                    &mut appearance,
                    inventory,
                )?
                .unwrap(),
        );
    }
    assert!(owner.tick(STEP, &jobs, 17)?);
    let mut window = Window::new();
    let mut result = None;
    let mut saved = 0;
    for i in 0..100 + SAMPLES {
        for (member, _, samples) in &mut members {
            member.animate(samples[i % 2]);
            member.submit(&game)?;
        }
        let start = Instant::now();
        let before = Queues::read(&owner, &jobs);
        let running = owner.tick(STEP, &jobs, 17)?;
        let after = Queues::read(&owner, &jobs);
        let cost = start.elapsed();
        assert!(running);
        assert_eq!(before.commands, members.len());
        assert_eq!(after.commands, 0);
        if i >= 100 {
            result = window.record(cost, Duration::ZERO, before, after);
        }
        while let Ok(job) = rx.try_recv() {
            let Work::Positions { positions, .. } = job else {
                panic!("unexpected worker request")
            };
            assert_eq!(positions.len(), members.len());
            saved += 1;
        }
    }
    assert_eq!(saved, 7);
    assert_eq!(views.len(), members.len());
    Ok(result.unwrap())
}

/// Reports an opt-in CPU measurement for two dense visibility workloads.
///
/// # Errors
///
/// Propagates benchmark and report output failures.
///
/// # Panics
///
/// Fails if a simulated step loses input or a checkpoint.
#[test]
#[ignore = "manual release-profile CPU measurement, see docs/PERFORMANCE.md"]
fn crowded_tick_measurement() -> anyhow::Result<()> {
    for observers in [32, 128] {
        let summary = dense(observers)?;
        writeln!(
            std::io::stdout().lock(),
            "observers={observers} ticks={SAMPLES} p95_us={} p99_us={} peak_us={} over_budget={} queued_at_end_ticks={}",
            summary.p95_us,
            summary.p99_us,
            summary.peak_us,
            summary.over_budget,
            summary.commands_pending,
        )?;
    }
    Ok(())
}
