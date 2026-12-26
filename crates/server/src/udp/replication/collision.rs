//! Tick-owned map queries and bounded corrections for blocked walking.

use super::{Body, Hub, SessionId, windows::Changes};
use crate::events::{Action, Edit, Event, Notice};
use protocol::{environment::Teleport, login::Error, objects::Square, state::Climb};
use std::time::Duration;
use world::geometry::{
    collision::{self, Surface},
    terrain,
};

/// Minimum active time between two reliable corrections to one generation.
const CORRECTION_INTERVAL: Duration = Duration::from_millis(500);

/// Server lifetime of a single climb entry. The wire record has no duration.
const CLIMB_LIMIT: Duration = Duration::from_secs(3);

/// One generation's immutable directed crossing, including a cached veto.
#[derive(Clone, Copy)]
pub(super) struct Crossing {
    /// Validated endpoint pair and optional exact pane ordinal.
    plan: Climb,
    /// Expiration on the owner's active clock.
    expires: Duration,
    /// False after a veto or consumption. Retries cannot renew it.
    allowed: bool,
}

/// Checks that `position` lies on `tile` without converting untrusted floats to indices.
fn on(position: [f32; 3], tile: [i32; 3]) -> bool {
    position.map(|x| f64::from(x.floor())) == tile.map(f64::from)
}

/// The map address and axis of a single edge that a state entry may cross.
#[derive(Clone, Copy)]
struct Aperture {
    /// East or south owner of the edge.
    host: [i32; 3],
    /// The north edge when true and the west edge otherwise.
    north: bool,
}

/// Applies the exception exclusively to the matching owner.
impl Aperture {
    /// Releases the directed edge on `surface` for one traversal at `square`.
    fn apply(self, square: [i32; 3], surface: &mut Surface) {
        if square != self.host {
            return;
        }
        if self.north {
            surface.tile.hoppable_north = false;
            surface.tile.window_north = false;
            surface.barriers.walk &= !collision::NORTH;
        } else {
            surface.tile.hoppable_west = false;
            surface.tile.window_west = false;
            surface.barriers.walk &= !collision::WEST;
        }
    }
}

/// Reads the committed door and window layer without borrowing item queues.
impl Changes {
    /// Resolves the map at `square` without the furniture occupancy layer.
    fn base_surface(&self, square: [i32; 3]) -> Option<Surface> {
        let tile = terrain::tile(square)?;
        let mut current = Surface {
            tile,
            barriers: self.barriers(square, tile),
        };
        self.edits.apply(square, &mut current);
        Some(current)
    }

    /// Checks boundaries between `from` and `to` independently of action range.
    ///
    /// An owner without an installed reset has no intervening map objects.
    /// A live listener installs the map before admitting any sessions.
    pub(in crate::udp::replication) fn clear_reach(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        !self.mapped || collision::reach(from, to, |p| self.base_surface(p))
    }
}

/// Combines mutable world layers at the current tick revision.
impl Hub {
    /// Returns whether the active reset has been installed.
    pub(in crate::udp::replication) fn mapped(&self) -> bool {
        self.windows.mapped
    }

    /// Resolves the committed walking surface at integer `square`, if known.
    pub(in crate::udp::replication) fn surface(&self, square: [i32; 3]) -> Option<Surface> {
        let mut current = self.windows.base_surface(square)?;
        if current.tile.movable && self.furniture_blocks(square) {
            current.tile.solid_trans = true;
        }
        Some(current)
    }

    /// Validates the actual endpoints and unique edge selected by `plan`.
    ///
    /// The supported state has no counter, rope or drop. Require ordinary,
    /// unoccupied support on both sides and no overlapping rigid collider.
    fn aperture(&self, plan: Climb) -> Option<Aperture> {
        let Climb { start, end, window } = plan;
        let dx = start[0].abs_diff(end[0]);
        let dy = start[1].abs_diff(end[1]);
        if start[2] != end[2] || !matches!((dx, dy), (0, 1) | (1, 0)) {
            return None;
        }
        for square in [start, end] {
            let t = self.surface(square)?.tile;
            if !t.floor || t.water || t.solid || t.solid_trans || t.stairs.is_some() {
                return None;
            }
        }
        let north = dy != 0;
        let host = [start[0].max(end[0]), start[1].max(end[1]), start[2]];
        let opposite = if host == start { end } else { start };
        let Surface { tile, barriers } = self.surface(host)?;
        let (edge, pane, fence, rigid) = if north {
            (
                collision::NORTH,
                tile.window_north,
                tile.hoppable_north,
                tile.north || tile.door_north,
            )
        } else {
            (
                collision::WEST,
                tile.window_west,
                tile.hoppable_west,
                tile.west || tile.door_west,
            )
        };
        if rigid || barriers.reach & edge != 0 {
            return None;
        }
        if let Some(index) = window {
            use world::geometry::{WindowCondition, window_placement};
            let square = Square {
                x: host[0],
                y: host[1],
                z: i8::try_from(host[2]).ok()?,
            };
            if !pane || self.windows.reserved_pane(square) {
                return None;
            }
            let sides = if let Some(site) = window_placement(host, index) {
                if !matches!(
                    site.condition,
                    WindowCondition::Intact
                        | WindowCondition::Shattered
                        | WindowCondition::Removed
                        | WindowCondition::Mutable
                ) {
                    return None;
                }
                site.landing
            } else {
                world::geometry::pane(host, index)?
            };
            if sides.opposite != opposite {
                return None;
            }
        } else if pane || !fence {
            return None;
        }
        Some(Aperture { host, north })
    }

    /// Binds a checked `plan` at reported `position` to `session` for one crossing.
    ///
    /// # Errors
    ///
    /// Rejects uninstalled terrain, stale identity, occupied or blocked edges
    /// and competing actions. A veto only remembers the denied request.
    pub(super) fn begin_climb(
        &mut self,
        session: SessionId,
        position: [f32; 3],
        plan: Climb,
    ) -> Result<(), Error> {
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        if !self.mapped()
            || actor.inventory.is_none()
            || actor.changes.is_none()
            || self.riding(session)
            || self.windows.timed(session)
            || self.items.has_pending(session)
            || !on(position, plan.start)
            || !on(actor.position, plan.start)
        {
            return Err(Error::Field);
        }
        if let Some(current) = actor.climb
            && current.expires > self.elapsed
        {
            return if current.plan == plan {
                Ok(())
            } else {
                Err(Error::Field)
            };
        }
        let aperture = self.aperture(plan).ok_or(Error::Field)?;
        let [x, y, z] = plan.end;
        let landing = [
            f32::from(u16::try_from(x).map_err(|_| Error::Field)?) + 0.5,
            f32::from(u16::try_from(y).map_err(|_| Error::Field)?) + 0.5,
            f32::from(i8::try_from(z).map_err(|_| Error::Field)?),
        ];
        if !self.segment(actor.position, landing, Some(aperture)) {
            return Err(Error::Field);
        }
        let event = Event {
            session,
            action: Action::AllowClimb {
                start: plan.start,
                end: plan.end,
                window: plan.window,
            },
        };
        let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
        let allowed = self.events.permits(event, Edit::None);
        actor.climb = Some(Crossing {
            plan,
            allowed,
            expires: self.elapsed.saturating_add(CLIMB_LIMIT),
        });
        if allowed {
            self.events.emit(Notice::Applied(event));
        }
        Ok(())
    }

    /// Sweeps `from` to `to` through every obstacle except the authorized `aperture`.
    fn segment(&self, from: [f32; 3], to: [f32; 3], aperture: Option<Aperture>) -> bool {
        collision::walk(from, to, |p| {
            let mut s = self.surface(p)?;
            if let Some(edge) = aperture {
                edge.apply(p, &mut s);
            }
            Some(s)
        }) && !self.vehicle_blocks(from, to)
    }

    /// Checks a budget-approved walk `from` the last position `to` the new report.
    ///
    /// A rejected segment never mutates the owner's position or interest index.
    /// Only `session` may receive the correction and only while on foot.
    pub(in crate::udp) fn clear_step(
        &mut self,
        session: SessionId,
        from: [f32; 3],
        to: [f32; 3],
    ) -> bool {
        let permit = self.members.get(&session).and_then(|member| member.climb);
        let edge = permit
            .filter(|c| {
                c.allowed
                    && c.expires > self.elapsed
                    && on(from, c.plan.start)
                    && (on(to, c.plan.start) || on(to, c.plan.end))
            })
            .and_then(|c| self.aperture(c.plan));
        let clear = !self.mapped() || self.segment(from, to, edge);
        if let Some(c) = permit
            && (edge.is_none() || !clear || !on(to, c.plan.start))
            && let Some(actor) = self.members.get_mut(&session)
        {
            actor.climb = if clear && !on(to, c.plan.start) {
                None
            } else {
                Some(Crossing {
                    allowed: false,
                    ..c
                })
            };
        }
        if clear {
            return true;
        }
        tracing::trace!(client_id = session.0, ?from, ?to, "blocked walking segment");
        self.correct_position(session, from);
        false
    }

    /// Queues a private correction to the approved `from` position of `session`.
    ///
    /// Ownership of a vehicle must already have been released for this generation.
    pub(super) fn correct_position(&mut self, session: SessionId, from: [f32; 3]) {
        let Some(member) = self.members.get_mut(&session) else {
            return;
        };
        if member.position != from
            || member
                .corrected
                .is_some_and(|last| self.elapsed.saturating_sub(last) < CORRECTION_INTERVAL)
        {
            return;
        }
        let correction = Teleport {
            player: member.id,
            position: from,
        };
        match correction.encode() {
            Ok(body) => {
                member.corrected = Some(self.elapsed);
                if let Err(error) = member.mailbox.private_reply(Body::from(body)) {
                    tracing::debug!(client_id=session.0,%error,"movement correction queue unavailable");
                }
            }
            Err(error) => {
                tracing::error!(client_id=session.0,%error,"invalid approved position for movement correction")
            }
        }
    }
}
