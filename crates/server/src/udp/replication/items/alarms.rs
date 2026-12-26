//! Owner and floor alarm schedules, staged without a timed-action reference.

use super::*;
use protocol::{
    character::Alarm,
    reference::{
        self, Direction,
        Value::{Bool, I8, I16, I32},
    },
};

/// One verified address and a full schedule, or a request to stop ringing.
#[derive(Clone, Copy)]
struct Request {
    /// Existing instance, never allocated by the request.
    item: ItemId,
    /// World placement, absent for the primary player's root.
    square: Option<Square>,
    /// Full update, absent for the short stop form.
    alarm: Option<Alarm>,
}

/// Resolves only the admitted variants of the reference layouts.
impl Request {
    /// Checks the client `body` and separates its address from the proposed update.
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, foreign player slots, unknown variants or item IDs.
    fn read(body: &[u8]) -> Result<Self, Error> {
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let (square, id, operation) = match (body, fields.as_slice()) {
            ([0x86, 0, 140, ..], [I16(0), I32(id), rest @ ..]) => (None, *id, rest),
            ([0x86, 0, 141, ..], [I32(x), I32(y), I8(z), I32(id), rest @ ..]) => (
                Some(Square {
                    x: *x,
                    y: *y,
                    z: *z,
                }),
                *id,
                rest,
            ),
            _ => return Err(Error::Message),
        };
        let alarm = match operation {
            [Bool(true)] => None,
            [
                Bool(false),
                I32(hour),
                I32(minute),
                I32(suppressed),
                Bool(enabled),
            ] => Some(Alarm {
                hour: *hour,
                minute: *minute,
                suppressed: *suppressed,
                enabled: *enabled,
            }),
            _ => return Err(Error::Field),
        };
        Ok(Self {
            item: ItemId(id),
            square,
            alarm,
        })
    }

    /// Encodes this validated operation for the server-assigned `owner`.
    ///
    /// # Errors
    ///
    /// Rejects an invalid OnlineID, placement or schedule.
    fn report(self, owner: OnlineId) -> Result<Body, Error> {
        let (id, mut fields) = match self.square {
            Some(p) => (141, vec![I32(p.x), I32(p.y), I8(p.z)]),
            None => (140, vec![I16(owner.0)]),
        };
        fields.extend([I32(self.item.0), Bool(self.alarm.is_none())]);
        if let Some(alarm) = self.alarm {
            fields.extend([
                I32(alarm.hour),
                I32(alarm.minute),
                I32(alarm.suppressed),
                Bool(alarm.enabled),
            ]);
        }
        reference::encode(id, Direction::Server, &fields)
            .map(Body::from)
            .map_err(|_| Error::Field)
    }

    /// Computes the idle schedule from the prior value and current world `hours`.
    ///
    /// # Errors
    ///
    /// Rejects a suppression outside the current multiplayer minute bucket
    /// and attempts to silence a disabled or unscheduled alarm.
    fn setting(self, prior: Alarm, hours: f64) -> Result<Alarm, Error> {
        let bucket = (hours * 6.0).floor().rem_euclid(6.0) * 10.0;
        if let Some(next) = self.alarm {
            if next.suppressed != -1 && f64::from(next.suppressed) != bucket {
                return Err(Error::Field);
            }
            return Ok(next);
        }
        if !prior.enabled
            || hours < 9.0
            || hours.floor().rem_euclid(24.0) != f64::from(prior.hour)
            || bucket != f64::from(prior.minute)
        {
            return Err(Error::Field);
        }
        Ok(Alarm {
            suppressed: prior.minute,
            ..prior
        })
    }
}

/// A conditional in-place floor change reserved until worker completion.
pub(super) struct Change {
    /// Original row for the worker's exact comparison.
    pub(super) before: Arc<FloorDrop>,
    /// Canonical insertion at the same index and original placement time.
    pub(super) after: Arc<FloorDrop>,
    /// Committed pickup and subsequent edit source.
    pub(super) clock: Clothing,
}

/// Coordinates direct schedule changes with the item and square reservation tables.
impl Hub {
    /// Stages a carried or loose alarm update from authenticated `session`.
    ///
    /// The client `body` cannot introduce items or other state. Identical
    /// schedules need no write. Cancellation returns the previous setting.
    ///
    /// # Errors
    ///
    /// Rejects malformed or stale requests, unknown items, inaccessible
    /// placements, conflicting proposals and unrepresentable schedules.
    pub(in crate::udp::replication) fn alarm_clock(
        &mut self,
        session: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        if self.items.has_pending(session) || self.windows.timed(session) || actor.changes.is_none()
        {
            return Err(Error::Field);
        }
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let defs = self.items.definitions.as_deref().ok_or(Error::Index)?;
        let request = Request::read(body)?;
        let Request {
            item,
            square,
            alarm,
        } = request;
        let (old, placement) = match square {
            None => (inventory.get(item).ok_or(Error::Index)?, None),
            Some(tile) => {
                if !actor.known_items.contains(&item)
                    || !in_floor_window(actor, tile)
                    || !reachable(&self.windows, actor.position, tile)
                {
                    return Err(Error::Index);
                }
                self.items
                    .check_reservations(session, item, tile, None, None)?;
                let entry = self
                    .items
                    .square(tile)
                    .find(|entry| entry.row.item == item)
                    .ok_or(Error::Index)?;
                (&entry.garment, Some(entry.row.clone()))
            }
        };
        let prior = old.alarm().ok_or(Error::Field)?;
        let setting = request.setting(prior, self.items.hours)?;
        if prior == setting {
            return Ok(());
        }
        let mut next = inventory.clone();
        let transfer = if let Some(before) = placement {
            let clock = Clothing::alarm_clock(item, setting, defs)?;
            let after = Arc::new(before.with_alarm(&clock)?);
            Some(Transfer::Alarm(Arc::new(Change {
                before,
                after,
                clock,
            })))
        } else {
            next.set_alarm(item, setting, defs)?;
            None
        };
        let correction = Request {
            alarm: Some(prior),
            ..request
        }
        .report(actor.id)?;
        let report = request.report(actor.id)?;
        let event = Event {
            session,
            action: Action::AlarmClock {
                item,
                square,
                stop: alarm.is_none(),
            },
        };
        if !self.events.permits(event, Edit::None) {
            return actor.mailbox.private_reply(correction);
        }
        self.items.pending.insert(
            session,
            Pending {
                event,
                reference: None,
                deadline: Instant::now(),
                next,
                appearance: None,
                clothing: None,
                visuals: None,
                hands: None,
                transaction: false,
                replies: Replies::Alarm { correction, report },
                transfer,
                placements: Vec::new(),
                result: None,
            },
        );
        Ok(())
    }

    /// Replaces the cached floor `source` and sends `report` to introduced viewers.
    ///
    /// The acting `session` follows its own private reply rules. A queued
    /// introduction is replaced with `after` so it cannot race with an
    /// unordered schedule or placement update.
    pub(super) fn publish_floor_update(
        &mut self,
        session: SessionId,
        source: &Arc<FloorDrop>,
        after: Placed,
        report: &Body,
    ) {
        let Some(entry) = self
            .items
            .chunks
            .get_mut(&chunk(source.square))
            .and_then(|entries| entries.iter_mut().find(|e| Arc::ptr_eq(&e.row, source)))
        else {
            tracing::error!(
                client_id = session.0,
                item_id = source.item.0,
                "reserved floor instance missing after commit"
            );
            return;
        };
        *entry = after;
        for &peer in self.items.viewers.get(&source.item).into_iter().flatten() {
            if peer == session {
                continue;
            }
            let Some(actor) = self.members.get_mut(&peer) else {
                continue;
            };
            if let Some(body) = self.items.loading.get_mut(&peer).and_then(|queue| {
                queue
                    .iter_mut()
                    .find(|body| &***body == source.body.as_slice())
            }) {
                *body = entry.body.clone();
                continue;
            }
            if in_floor_window(actor, source.square)
                && actor.mailbox.private_reply(report.clone()).is_err()
            {
                actor.changes = None;
            }
        }
    }
}
