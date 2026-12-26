//! One complete simulation step and its fixed-size performance measurements.

use super::{Loop, STEP, Work, mpsc};
use std::time::Duration;

/// Thirty seconds of completed ticks at the nominal 20 Hz cadence.
const SAMPLES: usize = 600;

/// Keeps the live and measured step paths identical.
impl Loop {
    /// Advances once by `delta` and offers pending writes to `jobs` for `reset`.
    ///
    /// Returns false on shutdown before ordinary settlement and checkpoint work.
    ///
    /// # Errors
    ///
    /// Reports an unavailable worker after the simulation has advanced.
    pub(super) fn tick(
        &mut self,
        delta: Duration,
        jobs: &mpsc::Sender<Work>,
        reset: i32,
    ) -> anyhow::Result<bool> {
        if !self.step(delta) {
            return Ok(false);
        }
        self.hub.settle(jobs, reset, self.elapsed());
        self.hub.settle_factions(jobs, reset);
        self.hub.settle_trades(jobs, reset);
        self.hub.settle_authors(jobs, reset);
        self.hub.settle_symbols(jobs);
        self.hub.settle_windows(jobs, reset);
        self.hub.publish_wrecks(tokio::time::Instant::now());
        self.hub.publish_sedan(tokio::time::Instant::now());
        self.hub.publish_car_sound();
        self.hub.publish_grid();
        self.flush(jobs, reset)?;
        Ok(true)
    }
}

/// A point-in-time sample of the three bounded owner queues.
#[derive(Default, Clone, Copy)]
pub(super) struct Queues {
    /// Queued membership and motion commands, excluding reserved leaves.
    commands: usize,
    /// Queued player services and actions.
    actions: usize,
    /// Occupied worker slots, including producer reservations.
    worker: usize,
    /// No available command permits after accounting for reserved leaves.
    commands_full: bool,
    /// No available action permits.
    actions_full: bool,
    /// No available worker permits.
    worker_full: bool,
}

/// Instantaneous measurements, independent of the tick's admission decisions.
impl Queues {
    /// Reads `owner` inputs and worker `jobs` without reserving any capacity.
    pub(super) fn read(owner: &Loop, jobs: &mpsc::Sender<Work>) -> Self {
        let available = jobs.capacity();
        Self {
            commands: owner.commands.len(),
            actions: owner.actions.len(),
            worker: jobs.max_capacity().saturating_sub(available),
            commands_full: owner.commands.capacity() == 0,
            actions_full: owner.actions.capacity() == 0,
            worker_full: available == 0,
        }
    }
}

/// Aggregate results for a full measurement window.
#[derive(Default)]
pub(super) struct Summary {
    /// Nearest-rank 95th percentile of work in microseconds.
    p95_us: u64,
    /// Nearest-rank 99th percentile of work in microseconds.
    p99_us: u64,
    /// Longest measured step in microseconds.
    peak_us: u64,
    /// Maximum delay from the scheduled wake in microseconds.
    wake_lag_us: u64,
    /// Completed steps taking longer than the entire tick budget.
    over_budget: usize,
    /// Steps finishing after the next scheduled boundary, including wake delay.
    late: usize,
    /// Maximum command depth before or after processing.
    commands_peak: usize,
    /// Maximum action depth before or after processing.
    actions_peak: usize,
    /// Maximum worker slots in use before or after processing.
    worker_peak: usize,
    /// Ticks with no available command permits at either observation.
    commands_full: usize,
    /// Ticks with no available action permits at either observation.
    actions_full: usize,
    /// Ticks with no available worker permits at either observation.
    worker_full: usize,
    /// Ticks with commands still queued at the end of settlement.
    commands_pending: usize,
    /// Ticks with actions still queued at the end of settlement.
    actions_pending: usize,
}

/// Structured output at most once per 600 completed ticks.
impl Summary {
    /// Logs the completed window without player data or individual packet details.
    pub(super) fn report(self) {
        tracing::debug!(
            ticks = SAMPLES,
            p95_us = self.p95_us,
            p99_us = self.p99_us,
            peak_us = self.peak_us,
            wake_lag_us = self.wake_lag_us,
            over_budget_ticks = self.over_budget,
            late_ticks = self.late,
            commands_peak = self.commands_peak,
            actions_peak = self.actions_peak,
            worker_peak = self.worker_peak,
            commands_full_ticks = self.commands_full,
            actions_full_ticks = self.actions_full,
            worker_full_ticks = self.worker_full,
            commands_pending_ticks = self.commands_pending,
            actions_pending_ticks = self.actions_pending,
            "simulation tick window"
        );
    }
}

/// Fixed sample storage reused across windows, with no per-tick allocation.
pub(super) struct Window {
    /// Step durations in microseconds, sorted only after the last sample.
    work: [u64; SAMPLES],
    /// Number of initialized samples in the current window.
    used: usize,
    /// In-progress queue and timing counters.
    totals: Summary,
}

/// Converts `duration` to whole microseconds, saturating at the output limit.
fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

/// Collects one sample per completed tick, outside all timer waits.
impl Window {
    /// Starts with an empty set of observations.
    pub(super) fn new() -> Self {
        Self {
            work: [0; SAMPLES],
            used: 0,
            totals: Summary::default(),
        }
    }

    /// Records `work`, scheduler `lag` and the queues `before` and `after` a tick.
    ///
    /// Returns a summary only at a complete window boundary. Time comparisons
    /// retain full precision even when the displayed microseconds are equal.
    pub(super) fn record(
        &mut self,
        work: Duration,
        lag: Duration,
        before: Queues,
        after: Queues,
    ) -> Option<Summary> {
        let totals = &mut self.totals;
        totals.wake_lag_us = totals.wake_lag_us.max(micros(lag));
        totals.over_budget += usize::from(work > STEP);
        totals.late += usize::from(work.saturating_add(lag) > STEP);
        totals.commands_peak = totals
            .commands_peak
            .max(before.commands)
            .max(after.commands);
        totals.actions_peak = totals.actions_peak.max(before.actions).max(after.actions);
        totals.worker_peak = totals.worker_peak.max(before.worker).max(after.worker);
        totals.commands_full += usize::from(before.commands_full || after.commands_full);
        totals.actions_full += usize::from(before.actions_full || after.actions_full);
        totals.worker_full += usize::from(before.worker_full || after.worker_full);
        totals.commands_pending += usize::from(after.commands != 0);
        totals.actions_pending += usize::from(after.actions != 0);
        self.work[self.used] = micros(work);
        self.used += 1;
        if self.used != SAMPLES {
            return None;
        }
        self.used = 0;
        self.work.sort_unstable();
        totals.p95_us = self.work[(95 * SAMPLES).div_ceil(100) - 1];
        totals.p99_us = self.work[(99 * SAMPLES).div_ceil(100) - 1];
        totals.peak_us = self.work[SAMPLES - 1];
        Some(std::mem::take(totals))
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/udp/game/ticks.rs"]
mod tests;
