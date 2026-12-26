//! Authenticated construction, demolition and sided wooden barricades.
//!
//! The tick stages both the inventory and the physical slot. Neither is
//! observable while the player can cancel or SQLite can reject the edit.

use super::*;
use protocol::{
    construction::{self, Build, Corner, Kind, Material, Phase as ResultPhase, Request},
    objects::construction::WallKind,
};
use world::geometry::{
    edits::{self, PLANK_HEALTH, Record, Shape},
    structures,
};

/// Returns the signed location of `square`.
fn point(square: Square) -> [i32; 3] {
    [square.x, square.y, i32::from(square.z)]
}

/// Converts `at` into its checked object address.
///
/// # Errors
///
/// Rejects a floor outside the signed byte range.
fn address([x, y, z]: [i32; 3]) -> Result<Square, Error> {
    Ok(Square {
        x,
        y,
        z: i8::try_from(z).map_err(|_| Error::Index)?,
    })
}

/// Tests exact square membership without narrowing submitted `position` to `at`.
fn standing(position: [f32; 3], at: [i32; 3]) -> bool {
    position.map(|x| f64::from(x.floor())) == at.map(f64::from)
}

/// Checks whether demolition can invalidate a static short-range storage mask.
///
/// A committed edge must lie between `position` and `target`. The swept
/// reach check on `map` is still mandatory, including both diagonal legs.
pub(super) fn changed_reach(map: &windows::Changes, position: [f32; 3], target: [i32; 3]) -> bool {
    let [x, y, z] = target;
    let [px, py, pz] = position.map(|v| f64::from(v.floor()));
    let dx = px - f64::from(x);
    let dy = py - f64::from(y);
    if pz != f64::from(z) || dx.abs() > 1. || dy.abs() > 1. || !dx.is_finite() || !dy.is_finite() {
        return false;
    }
    let sx = x + match dx {
        1. => 1,
        -1. => -1,
        _ => 0,
    };
    let sy = y + match dy {
        1. => 1,
        -1. => -1,
        _ => 0,
    };
    [x, sx].into_iter().any(|a| {
        [y, sy].into_iter().any(|b| {
            map.edits.at([a, b, z]).is_some_and(|row| {
                matches!(row.shape, Shape::Removed | Shape::Wall { level: 0, .. })
                    && structures::wall(row.host, row.index).is_some()
                    && if row.north {
                        dy != 0. && b == y.max(sy)
                    } else {
                        dx != 0. && a == x.max(sx)
                    }
            })
        })
    })
}

/// Builds an ordered acceptance for `actor`, `reference`, `duration` and the `build` family.
///
/// # Errors
///
/// Rejects out-of-range durations or identities.
pub(super) fn accept(
    actor: &Presence,
    reference: ActionId,
    duration: Duration,
    build: bool,
) -> Result<Body, Error> {
    let ms = i64::try_from(duration.as_millis()).map_err(|_| Error::Length)?;
    if !build {
        return encode(Packet::TimedResult {
            action: reference,
            player: actor.id,
            duration: Some(ms),
        });
    }
    Ok(construction::phase(build, reference, actor.id, ResultPhase::Accept(ms))?.into())
}

/// Refuses `reference` for `actor` in the original `build` family.
///
/// # Errors
///
/// Rejects invalid identities or an unavailable private queue.
pub(super) fn decline(actor: &Presence, reference: ActionId, build: bool) -> Result<(), Error> {
    if !build {
        return Hub::refuse(actor, reference, false);
    }
    let body = construction::phase(build, reference, actor.id, ResultPhase::Reject)?;
    actor
        .mailbox
        .inventory(body.into(), 1)
        .then_some(())
        .ok_or(Error::Length)
}

/// A validated map comparison and its exact inventory exchange.
pub(super) struct Change {
    /// Physical object slot, which may be across the boundary from the owner.
    pub(super) square: Square,
    /// Owner of the collision edge.
    pub(super) host: Square,
    /// The other side of the reserved edge.
    pub(super) opposite: Square,
    /// Kept instance selected from the authenticated inventory.
    pub(super) tool: ItemId,
    /// Durable before and after plus all instance reservations.
    pub(super) edit: profiles::building::Edit,
    /// The authorized side, fixed until the transaction starts.
    origin: Square,
    /// Hand references at admission, including a possible second-hand plank.
    hands: [Option<ItemId>; 2],
}

/// Immutable revalidation before the worker owns the edit.
impl Change {
    /// Checks the current session, reservations and geometry in `hub` for `session`.
    pub(super) fn current(&self, hub: &Hub, session: SessionId) -> bool {
        let Some(actor) = hub.members.get(&session) else {
            return false;
        };
        let Some((_, inventory)) = &actor.inventory else {
            return false;
        };
        let Some(row) = self.edit.after.or(self.edit.before) else {
            return false;
        };
        let target = Object {
            square: self.host,
            index: row.index,
        };
        actor.changes.is_some()
            && hub.mapped()
            && !hub.riding(session)
            && standing(actor.position, point(self.origin))
            && inventory.get(self.tool).is_some()
            && inventory.hand_ids() == self.hands
            && self
                .edit
                .consumed
                .iter()
                .all(|id| inventory.get(*id).is_some())
            && hub.windows.edits.at(row.square()) == self.edit.before
            && (!matches!(row.shape, Shape::Boards { .. }) || hub.windows.can_board(target))
            && [self.host, self.opposite].into_iter().all(|s| {
                !hub.windows.reserves_landing(s)
                    && !hub.windows.reserved_pane(s)
                    && (s.z != 0 || hub.car_clear([s.x, s.y]))
            })
            && (self.edit.before.is_some() || !hub.windows.has_glass(self.square))
            && hub.items.square(self.square).next().is_none()
            && !hub.items.furniture.reserved(row.square())
    }
}

/// A recipe and its fixed time in twenty-millisecond action units.
struct Plan {
    /// The physical square can contain at most one independently indexed edit.
    before: Option<Record>,
    /// Complete replacement, absent on removal of a player addition.
    after: Option<Record>,
    /// Selected root tool retained on success.
    tool: ItemId,
    /// Number of pristine planks consumed.
    wood: usize,
    /// Number of loose nails consumed.
    nails: usize,
    /// Returns one newly identified plank after a successful unbarricade.
    salvage: bool,
    /// Unedited, skill-adjusted duration.
    duration: Duration,
}

/// Checks the authenticated `inventory` for the first allowed tool in `kinds`.
///
/// # Errors
///
/// Rejects absent or worn tools, or an unequipped tool when `held` is required.
fn tool(inventory: &Inventory, kinds: &[&str], held: bool) -> Result<ItemId, Error> {
    inventory
        .items()
        .iter()
        .find(|item| {
            kinds.contains(&item.garment().kind)
                && !inventory.worn(item.id())
                && (!held || inventory.held(item.id()))
        })
        .map(Clothing::id)
        .ok_or(Error::Field)
}

/// Reads a bounded `name` level from `xp`, treating absent perks as untrained.
///
/// # Errors
///
/// Rejects inconsistent server-owned skill values.
fn skill(xp: &protocol::vitals::Xp, name: &str) -> Result<u8, Error> {
    let n = xp
        .levels
        .iter()
        .find(|(k, _)| k == name)
        .map_or(0, |(_, n)| *n);
    u8::try_from(n)
        .ok()
        .filter(|n| *n <= 10)
        .ok_or(Error::Field)
}

/// Resolves the opening for `build` from its submitted side and exact rotation.
///
/// # Errors
///
/// Rejects foreign art, wrong faces, unsupported terrain and ambiguous targets.
fn support(build: &Build<'_>) -> Result<Object, Error> {
    let mut at = point(build.square);
    let (north, sprite) = match build.face {
        1 => (false, "carpentry_01_8"),
        2 => (true, "carpentry_01_9"),
        3 => {
            at[0] = at[0].checked_add(1).ok_or(Error::Index)?;
            (false, "carpentry_01_0")
        }
        4 => {
            at[1] = at[1].checked_add(1).ok_or(Error::Index)?;
            (true, "carpentry_01_1")
        }
        _ => return Err(Error::Field),
    };
    if !build.sprite.is_empty() && build.sprite != sprite {
        return Err(Error::Field);
    }
    let mut matches = (0..i16::from(structures::count(at).ok_or(Error::Index)?))
        .filter(|&i| edits::opening(at, i).is_some_and(|other| (other[1] != at[1]) == north));
    let index = matches.next().ok_or(Error::Index)?;
    if matches.next().is_some() {
        return Err(Error::Index);
    }
    Ok(Object {
        square: address(at)?,
        index,
    })
}

/// Resolves a fixed wall `build` on `map` with `woodwork` and the supplied `inventory`.
///
/// # Errors
///
/// Rejects unsupported names, mismatched rotations, skill, slots or upgrade order.
fn wall(
    map: &windows::Changes,
    build: &Build<'_>,
    woodwork: u8,
    inventory: &Inventory,
    duration: Duration,
) -> Result<Plan, Error> {
    let (level, kind) = [
        (0, WallKind::Frame),
        (1, WallKind::Level1),
        (2, WallKind::Level2),
        (3, WallKind::Level3),
    ]
    .into_iter()
    .find(|(_, kind)| kind.entity() == build.entity)
    .ok_or(Error::Field)?;
    let north = build.face == 2;
    let (name, _) = crate::registry::wall_face(kind, north).ok_or(Error::Field)?;
    if !(1..=2).contains(&build.face) || (!build.sprite.is_empty() && build.sprite != name) {
        return Err(Error::Field);
    }
    let host = point(build.square);
    let before = map.edits.at(host);
    match before {
        None if level == 0 && structures::only_floor(host) => {}
        Some(row)
            if row.north == north
                && match row.shape {
                    Shape::Removed => level == 0,
                    Shape::Wall {
                        level: previous, ..
                    } => level > previous,
                    _ => false,
                } => {}
        _ => return Err(Error::Index),
    }
    let health = kind.max_health(woodwork).ok_or(Error::Field)?;
    Ok(Plan {
        before,
        after: Some(Record {
            host,
            index: 1,
            north,
            shape: Shape::Wall { level, health },
        }),
        tool: tool(inventory, &["Base.Hammer"], false)?,
        wood: 2,
        nails: if level == 0 { 2 } else { 4 },
        salvage: false,
        duration,
    })
}

/// Resolves demolition of `object` and `corner` on `map` with `inventory` and `strength`.
///
/// # Errors
///
/// Rejects missing tools, stale ordinals and unsupported assemblies.
fn demolish(
    map: &windows::Changes,
    object: Object,
    corner: Corner,
    inventory: &Inventory,
    strength: u8,
) -> Result<Plan, Error> {
    let host = point(object.square);
    let index = object.index;
    let before = map.edits.at(host);
    let original = structures::wall(host, index);
    let north = match before {
        Some(row) if row.index == index && matches!(row.shape, Shape::Wall { .. }) => row.north,
        None => original.ok_or(Error::Index)?.north,
        _ => return Err(Error::Index),
    };
    if corner != Corner::Whole && (corner == Corner::North) != north {
        return Err(Error::Field);
    }
    Ok(Plan {
        before,
        after: original.map(|_| Record {
            host,
            index,
            north,
            shape: Shape::Removed,
        }),
        tool: tool(
            inventory,
            &["Base.Sledgehammer", "Base.Sledgehammer2"],
            false,
        )?,
        wood: 0,
        nails: 0,
        salvage: false,
        duration: Duration::from_millis((300 - 10 * u64::from(strength)) * 20),
    })
}

/// Plans a change to an opening or wall from `actor` on `map` with the requested `kind`.
///
/// # Errors
///
/// Rejects untrusted openings, the wrong side, excess boards or missing resources.
fn plan(
    map: &windows::Changes,
    actor: &Presence,
    inventory: &Inventory,
    kind: &Kind<'_>,
) -> Result<Plan, Error> {
    let xp = inventory.experience().map_err(|_| Error::Field)?;
    let woodwork = skill(&xp, "Woodwork")?;
    let handy = u64::from(xp.traits.iter().any(|t| t == "base:handy"));
    let time = |base: u64, bonus: u64| {
        Duration::from_millis((base - 5 * u64::from(woodwork) - bonus * handy) * 20)
    };
    let (object, remove, duration, side) = match kind {
        Kind::Destroy { object, corner } => {
            return demolish(map, *object, *corner, inventory, skill(&xp, "Strength")?);
        }
        Kind::Build(build) => {
            if !build.containers.contains(&construction::Source::Inventory) {
                return Err(Error::Field);
            }
            if build.entity != "BarricadePlanks" {
                return wall(map, build, woodwork, inventory, time(200, 50));
            }
            (support(build)?, false, time(200, 50), Some(build.square))
        }
        Kind::Barricade {
            object,
            material: Material::Plank,
        } => (*object, false, time(100, 20), None),
        Kind::Unbarricade { object } => (*object, true, time(200, 20), None),
        _ => return Err(Error::Field),
    };
    let host = point(object.square);
    let index = object.index;
    let far = edits::opening(host, index).ok_or(Error::Index)?;
    let opposite = standing(actor.position, far);
    let square = if opposite { far } else { host };
    if !standing(actor.position, square)
        || side.is_some_and(|s| point(s) != square)
        || !map.can_board(object)
    {
        return Err(Error::Field);
    }
    let before = map.edits.at(square);
    let mut planks = match before {
        Some(Record {
            host: h,
            index: i,
            shape:
                Shape::Boards {
                    opposite: o,
                    planks,
                },
            ..
        }) if h == host && i == index && o == opposite => planks,
        None if !remove => [0; 4],
        _ => return Err(Error::Index),
    };
    let tool = if remove {
        *planks.iter_mut().rfind(|v| **v > 0).ok_or(Error::Field)? = 0;
        tool(inventory, &["Base.Crowbar", "Base.Hammer"], true)?
    } else {
        *planks.iter_mut().find(|v| **v == 0).ok_or(Error::Field)? = *PLANK_HEALTH
            .get(usize::from(woodwork))
            .ok_or(Error::Field)?;
        tool(inventory, &["Base.Hammer"], side.is_none())?
    };
    let after = (planks != [0; 4]).then_some(Record {
        host,
        index,
        north: host[1] != far[1],
        shape: Shape::Boards { opposite, planks },
    });
    Ok(Plan {
        before,
        after,
        tool,
        wood: usize::from(!remove),
        nails: 2 * usize::from(!remove),
        salvage: remove,
        duration,
    })
}

/// Exclusive construction reservations shared with opening and floor actions.
impl Store {
    /// Returns whether any pending edit needs `square` or its opposite side.
    pub(in crate::udp::replication) fn building_at(&self, square: Square) -> bool {
        self.pending.values().any(|p|matches!(&p.transfer,Some(Transfer::Construction(c)) if c.host==square || c.opposite==square))
    }
}

/// Admits validated requests and uses the ordinary cancellable inventory lifecycle.
impl Hub {
    /// Handles one fresh `request` from the authenticated `session`.
    ///
    /// # Errors
    ///
    /// Rejects stale references, overlapping actions and exhausted private queues.
    pub(in crate::udp::replication) fn construction(
        &mut self,
        session: SessionId,
        request: Request<'_>,
    ) -> Result<(), Error> {
        let reference = request.action;
        if let Kind::Cancel { build } = request.kind {
            if self.items.pending.get(&session).is_some_and(|p|p.result.is_none() &&
                matches!(p.event.action,Action::Construction{reference:r,build:b,..} if r==reference && build==b)){
                self.cancel_item(session,Some(reference));
                return Ok(());
            }
            return Err(Error::Field);
        }
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        let build = matches!(request.kind, Kind::Build(_));
        if actor.changes.is_none()
            || actor.inventory.is_none()
            || !fresh(actor, reference, false)
            || self.items.has_pending(session)
            || self.windows.timed(session)
        {
            return Err(Error::Field);
        }
        match self.prepare_construction(session, actor, request) {
            Ok((duration, accepted, pending)) => {
                self.approve_timed(session, reference, duration, Ok((accepted, pending)))
            }
            Err(error) => {
                tracing::debug!(
                    client_id = session.0,
                    action = reference.0,
                    ?error,
                    "declined construction"
                );
                let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
                if !actor.mailbox.admit_refusal() {
                    return Err(Error::Length);
                }
                decline(actor, reference, build)?;
                actor.completed[0] = Some(reference);
                Ok(())
            }
        }
    }

    /// Stages an exact `request` from `actor` in `session` before policy dispatch.
    ///
    /// # Errors
    ///
    /// Rejects unauthorized movement, insufficient materials, full slots,
    /// concurrent reservations or an unrepresentable inventory or map delta.
    fn prepare_construction(
        &self,
        session: SessionId,
        actor: &Presence,
        request: Request<'_>,
    ) -> Result<(Duration, Body, Pending), Error> {
        if !self.mapped() || self.riding(session) {
            return Err(Error::Field);
        }
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Index)?;
        let Plan {
            before,
            after,
            tool,
            wood,
            nails,
            salvage,
            duration,
        } = plan(&self.windows, actor, inventory, &request.kind)?;
        let record = after.or(before).ok_or(Error::Field)?;
        let host = address(record.host)?;
        let opposite = address(record.opposite())?;
        let square = address(record.square())?;
        let origin = if standing(actor.position, record.host) {
            host
        } else if standing(actor.position, record.opposite()) {
            opposite
        } else {
            return Err(Error::Index);
        };
        self.windows.edits.verify(before, after)?;
        self.items
            .check_reservations(session, tool, host, None, Some(opposite))?;
        let build = matches!(request.kind, Kind::Build(_));
        let legacy = matches!(request.kind, Kind::Barricade { .. });
        let mut next = inventory.clone();
        let mut consumed = Vec::with_capacity(wood + nails);
        let mut messages = Vec::new();
        let target = Container::Inventory(Actor::Online(actor.id));
        for (name, count) in [("Base.Plank", wood), ("Base.Nails", nails)] {
            let inputs = inventory
                .items()
                .iter()
                .filter(|item| {
                    item.garment().kind == name
                        && !inventory.worn(item.id())
                        && (!legacy || name != "Base.Plank" || inventory.held(item.id()))
                })
                .take(count);
            for item in inputs {
                next.take(item.id())?;
                consumed.push(item.id());
                messages.push(encode(Packet::Remove {
                    target,
                    item: item.id(),
                })?);
            }
        }
        if consumed.len() != wood + nails {
            return Err(Error::Field);
        }
        let returned = if salvage {
            let id = instance()?;
            let plank = Clothing::loot(
                id,
                "Plank",
                self.items.definitions.as_deref().ok_or(Error::Index)?,
            )?;
            messages.push(encode(Packet::Add {
                target,
                groups: vec![Group {
                    item: plank.item(),
                    second: None,
                }],
            })?);
            next.insert(plank)?;
            Some(id)
        } else {
            None
        };
        let change = Change {
            square,
            host,
            opposite,
            tool,
            origin,
            hands: inventory.hand_ids(),
            edit: profiles::building::Edit {
                before,
                after,
                consumed,
                returned,
            },
        };
        if !change.current(self, session) {
            return Err(Error::Field);
        }
        let hands = if next.hand_ids() != inventory.hand_ids() {
            Some((
                next.sync_hands(actor.id)?.into(),
                next.sync_public_hands(actor.id)?.into(),
            ))
        } else {
            None
        };
        let reference = request.action;
        messages.push(construction::phase(build, reference, actor.id, ResultPhase::Done)?.into());
        let action = Action::Construction {
            reference,
            tool,
            build,
            record,
            cleared: after.is_none(),
        };
        Ok((
            duration,
            accept(actor, reference, duration, build)?,
            Pending {
                event: Event { session, action },
                reference: Some(reference),
                deadline: Instant::now() + duration,
                next,
                appearance: None,
                clothing: None,
                visuals: None,
                hands,
                transaction: false,
                replies: Replies::Items(messages),
                transfer: Some(Transfer::Construction(Arc::new(change))),
                placements: Vec::new(),
                result: None,
            },
        ))
    }
}
