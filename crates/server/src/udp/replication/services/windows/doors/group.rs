//! Atomic multipart door state keyed by the first end of a verified chain.

use super::*;
use world::geometry::{DoorPanel, DoubleControl, double_control, garage_group};

/// A primary replay body and an optional second local root for a garage.
pub(super) type Replay = (Body, Option<(Object, Body)>);

/// Verified members in the order expected for one selected section.
pub(super) struct Group {
    /// Immutable primary key shared by every section.
    pub(super) anchor: Object,
    /// Selected member, then nearest predecessors, then nearest successors.
    members: Vec<DoorPanel>,
    /// Both footprints for an assembly that swings instead of rolling up.
    double: Option<Box<DoubleControl>>,
}

/// Converts one static `panel` to its protocol address, rejecting an invalid floor.
fn address(panel: &DoorPanel) -> Option<Object> {
    let [x, y, z] = panel.square;
    Some(Object {
        square: Square {
            x,
            y,
            z: i8::try_from(z).ok()?,
        },
        index: panel.index,
    })
}

/// Trusted assembly selection and encoding, independent of client flags.
impl Group {
    /// Looks up `object` and finds its canonical end if the entire group exists.
    fn lookup(object: Object) -> Option<Self> {
        let Square { x, y, z } = object.square;
        let position = [x, y, i32::from(z)];
        if let Some(control) = double_control(position, object.index) {
            let anchor = address(control.closed.first()?)?;
            if anchor != object {
                return None;
            }
            return Some(Self {
                anchor,
                members: control.closed.to_vec(),
                double: Some(Box::new(control)),
            });
        }
        let members = garage_group(position, object.index)?;
        let anchor = address(members.iter().find(|p| p.member == 1)?)?;
        Some(Self {
            anchor,
            members,
            double: None,
        })
    }

    /// Resolves a double door only through its stationary reporting `object`.
    pub(super) fn swing(object: Object) -> Option<Self> {
        Self::lookup(object).filter(|group| group.double.is_some())
    }

    /// Returns every occupied position in both the placed and moved footprints.
    fn positions(&self) -> impl Iterator<Item = &DoorPanel> {
        self.members
            .iter()
            .chain(self.double.iter().flat_map(|d| d.opened.iter()))
    }

    /// Accepts `report` only with the full ordered list of trusted addresses.
    pub(super) fn verified(report: &GarageReport) -> Option<Self> {
        let group = Self::lookup(report.door.object)?;
        (group.double.is_none()
            && group.members.len() == report.parts.len()
            && group
                .members
                .iter()
                .map(address)
                .eq(report.parts.iter().copied().map(Some)))
        .then_some(group)
    }

    /// Checks whether any affected chunk is already `reserved`.
    pub(super) fn touches(&self, reserved: impl Fn([i32; 2]) -> bool) -> bool {
        self.positions()
            .any(|panel| address(panel).is_none_or(|o| reserved(chunk(o.square))))
    }

    /// Reports whether `known` contains any explicit or unresolved overrides.
    fn overridden(&self, known: &Controls) -> bool {
        self.positions()
            .any(|panel| address(panel).is_none_or(|o| known.explicit.contains_key(&o.square)))
    }

    /// Returns the placed full-health value of the reporting end.
    pub(super) fn health(&self) -> i32 {
        self.double.as_ref().map_or(500, |control| control.health)
    }

    /// Builds a fresh update for the selected group in state `open`.
    ///
    /// The optional `player` is present only for a live observer.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent geometry or an unrepresentable envelope.
    pub(super) fn update(&self, open: bool, player: Option<OnlineId>) -> Result<Body, Error> {
        if self.double.is_some() {
            return Ok(DoorReport::leaf_state(self.anchor, open, self.health(), player)?.into());
        }
        let parts = self
            .members
            .iter()
            .map(address)
            .collect::<Option<Vec<_>>>()
            .ok_or(Error::Index)?;
        Ok(GarageReport::state(&parts, open, player)?.into())
    }

    /// Prepares a stable anonymous projection per loaded chunk for state `open`.
    ///
    /// The first message uses the canonical anchor. A garage spans at most
    /// six adjacent squares, so at most one other chunk needs its own root.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent membership on reselecting a root.
    pub(super) fn replay(&self, open: bool) -> Result<Replay, Error> {
        let canonical = Self::lookup(self.anchor).ok_or(Error::Index)?;
        let body = canonical.update(open, None)?;
        if self.double.is_some() {
            return Ok((body, None));
        }
        for panel in &canonical.members {
            let other = address(panel).ok_or(Error::Index)?;
            if chunk(other.square) != chunk(self.anchor.square) {
                let local = Self::lookup(other)
                    .filter(|g| g.anchor == self.anchor)
                    .ok_or(Error::Index)?;
                return Ok((body, Some((other, local.update(open, None)?))));
            }
        }
        Ok((body, None))
    }
}

/// Physical and transactional guards for the whole assembly.
impl Change {
    /// Rechecks the selected edge and current revision for `actor` in `hub`.
    pub(super) fn group_access(self, hub: &Hub, actor: &Presence) -> bool {
        let Some(group) = Group::lookup(self.object) else {
            return false;
        };
        let known = &hub.windows.doors;
        if self.group != Some(group.anchor) || group.overridden(known) {
            return false;
        }
        let current = known.mapped.get(&(group.anchor.square, group.anchor.index));
        let Some(panel) = group.members.first() else {
            return false;
        };
        if current.map_or(0, |row| row.revision) != self.revision
            || (current.is_none() && panel.initially_open == self.open)
        {
            return false;
        }
        let standing = |[x, y, z]: [i32; 3]| {
            let (Ok(x), Ok(y), Ok(z)) = (u16::try_from(x), u16::try_from(y), i8::try_from(z))
            else {
                return false;
            };
            actor.position.map(f32::floor) == [f32::from(x), f32::from(y), f32::from(z)]
        };
        if let Some(control) = &group.double {
            let footprint = if current.is_some_and(|s| s.open) {
                &control.opened
            } else {
                &control.closed
            };
            let reachable = footprint
                .iter()
                .any(|m| standing(m.square) || standing(m.opposite));
            return reachable
                && group.sweep().is_some_and(|area| {
                    area.visible(actor)
                        && area.tiles().all(|[x, y, z]| {
                            z != 0
                                || (hub.vehicles.door_clear([x, y], self.player)
                                    && hub.car_clear([x, y]))
                        })
                });
        }
        let unlocked = current.is_some() || panel.initially_open;
        let host = standing(panel.square) && (unlocked || panel.interior_side || panel.host_room);
        let other =
            standing(panel.opposite) && (unlocked || !panel.interior_side || panel.opposite_room);
        (host || other)
            && (self.open
                || group.members.iter().all(|member| {
                    [member.square, member.opposite]
                        .into_iter()
                        .all(|[x, y, z]| {
                            z != 0
                                || (hub.vehicles.door_clear([x, y], self.player)
                                    && hub.car_clear([x, y]))
                        })
                }))
    }

    /// Saves one revision for every member in `tx` under the active `reset`.
    ///
    /// # Errors
    ///
    /// Rejects missing characters, conflicting explicit locks, stale revisions
    /// and transitions that would repeat the current or initial state.
    pub(super) fn save_group(
        self,
        tx: &rusqlite::Transaction<'_>,
        reset: i32,
    ) -> anyhow::Result<()> {
        let Some(group) = Group::lookup(self.object) else {
            anyhow::bail!("missing door group");
        };
        ensure!(self.group == Some(group.anchor), "door group changed");
        let owner: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM characters WHERE player_id=?1 AND reset_id=?2 AND slot=0)",
            params![self.player.0, reset],
            |row| row.get(0),
        )?;
        ensure!(owner, "door group character changed");
        for panel in group.positions() {
            let [x, y, z] = panel.square;
            if z == 0 {
                let conflict: bool = tx.query_row(
                    "SELECT EXISTS(SELECT 1 FROM door_states WHERE reset_id=?1 AND x=?2 AND y=?3)",
                    params![reset, x, y],
                    |row| row.get(0),
                )?;
                ensure!(!conflict, "door group has an explicit lock");
            }
        }
        let Object {
            square: Square { x, y, z },
            index,
        } = group.anchor;
        let written = if self.revision == 0 {
            ensure!(
                group
                    .members
                    .first()
                    .is_some_and(|p| p.initially_open != self.open),
                "unchanged door group"
            );
            tx.execute(
                "INSERT INTO map_group_changes(reset_id,x,y,z,object_index,open,revision)
                VALUES(?1,?2,?3,?4,?5,?6,1)",
                params![reset, x, y, z, index, self.open],
            )?
        } else {
            tx.execute(
                "UPDATE map_group_changes SET open=?6,revision=revision+1
                 WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5
                 AND open<>?6 AND revision=?7",
                params![reset, x, y, z, index, self.open, self.revision],
            )?
        };
        ensure!(written == 1, "door group revision changed");
        Ok(())
    }
}

/// Startup restoration of complete door groups.
impl Changes {
    /// Rebuilds the replay slots for `reset` from `db` on the startup worker.
    ///
    /// # Errors
    ///
    /// Invalid or conflicting rows abort startup before world publication.
    pub(super) fn restore_groups(&mut self, db: &Connection, reset: i32) -> anyhow::Result<()> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS map_group_changes(
                reset_id INTEGER NOT NULL,
                x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
                y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
                z INTEGER NOT NULL CHECK(z BETWEEN -32 AND 31),
                object_index INTEGER NOT NULL CHECK(object_index BETWEEN 0 AND 127),
                open INTEGER NOT NULL CHECK(open IN (0,1)),
                revision INTEGER NOT NULL CHECK(revision>0),
                PRIMARY KEY(reset_id,x,y,z,object_index)
            ) STRICT;",
        )?;
        let mut query = db.prepare(
            "SELECT x,y,z,object_index,open,revision FROM map_group_changes
             WHERE reset_id=?1 ORDER BY z,y,x,object_index",
        )?;
        let mut rows = query.query([reset])?;
        while let Some(row) = rows.next()? {
            let anchor = Object {
                square: Square {
                    x: row.get(0)?,
                    y: row.get(1)?,
                    z: row.get(2)?,
                },
                index: row.get(3)?,
            };
            let value: u8 = row.get(4)?;
            let revision: i64 = row.get(5)?;
            let Some(group) = Group::lookup(anchor) else {
                anyhow::bail!("missing door group at {anchor:?}");
            };
            ensure!(
                value <= 1
                    && revision > 0
                    && group.anchor == anchor
                    && !group.overridden(&self.doors),
                "invalid door group at {anchor:?}"
            );
            let open = value == 1;
            let (body, extra) = group.replay(open)?;
            for (root, message) in [(anchor, body)].into_iter().chain(extra) {
                ensure!(
                    !self.doors.mapped.contains_key(&(root.square, root.index)),
                    "duplicate door group at {root:?}"
                );
                let slot = self.publish_map_door(root, open, revision, message);
                if let Some(area) = group.sweep() {
                    self.doors.link_sweep(root.square, slot, area);
                }
            }
        }
        Ok(())
    }
}

/// Axis-aligned extent of the eight squares needed for a moving pair.
#[derive(Clone, Copy)]
pub(super) struct Sweep {
    /// Minimum host coordinates on the shared floor.
    low: Square,
    /// Maximum host coordinates on the shared floor.
    high: Square,
}

/// Bounds use the four closed and four open placements, including the posts.
impl Group {
    /// Returns the full swept area for a double door or absence for a garage.
    pub(super) fn sweep(&self) -> Option<Sweep> {
        self.double.as_ref()?;
        let mut low = self.anchor.square;
        let mut high = low;
        for member in self.positions() {
            let [x, y, _] = member.square;
            low.x = low.x.min(x);
            low.y = low.y.min(y);
            high.x = high.x.max(x);
            high.y = high.y.max(y);
        }
        Some(Sweep { low, high })
    }
}

/// Queries against a trusted rectangular sweep.
impl Sweep {
    /// Iterates all tiles including the two inner squares between moved members.
    fn tiles(self) -> impl Iterator<Item = [i32; 3]> {
        (self.low.x..=self.high.x).flat_map(move |x| {
            (self.low.y..=self.high.y).map(move |y| [x, y, i32::from(self.low.z)])
        })
    }

    /// Requires both extreme chunks to be within the rectangular view of `viewer`.
    pub(super) fn visible(self, viewer: &Presence) -> bool {
        in_floor_window(viewer, self.low) && in_floor_window(viewer, self.high)
    }

    /// Tests whether a chunk `key` intersects the swept rectangle.
    pub(super) fn touches(self, key: [i32; 2]) -> bool {
        let [a, b] = chunk(self.low);
        let [u, v] = chunk(self.high);
        (a..=u).contains(&key[0]) && (b..=v).contains(&key[1])
    }
}

/// A cross-chunk group is replayed only through its stationary end.
pub(super) struct Link {
    /// Chunk containing the first door section.
    key: [i32; 2],
    /// Permanent replay slot in that chunk.
    slot: usize,
    /// All affected chunks must be visible before delivery.
    area: Sweep,
}

/// Sparse dependencies for doors spanning two or four different chunks.
impl Controls {
    /// Binds the stable `slot` of `root` to every chunk touched by `area`.
    pub(super) fn link_sweep(&mut self, root: Square, slot: usize, area: Sweep) {
        let [a, b] = chunk(area.low);
        let [u, v] = chunk(area.high);
        if [a, b] == [u, v] {
            return;
        }
        let key = chunk(root);
        for x in a..=u {
            for y in b..=v {
                let links = self.sweeps.entry([x, y]).or_default();
                if !links.iter().any(|r| r.key == key && r.slot == slot) {
                    links.push(Link { key, slot, area });
                }
            }
        }
    }

    /// Tests whether `viewer` can apply message `slot` of chunk `key` atomically.
    pub(in crate::udp::replication::services::windows) fn ready(
        &self,
        viewer: &Presence,
        key: [i32; 2],
        slot: usize,
    ) -> bool {
        self.sweeps.get(&key).is_none_or(|links| {
            links
                .iter()
                .all(|r| r.key != key || r.slot != slot || r.area.visible(viewer))
        })
    }
}

/// Scheduling across a moving group's footprint.
impl Changes {
    /// Requests the root alone when `session` loads another affected `key`.
    ///
    /// An existing cursor may still have the root ahead. In that case the
    /// normal traversal already covers this request.
    pub(in crate::udp::replication::services::windows) fn schedule_links(
        &mut self,
        session: SessionId,
        key: [i32; 2],
    ) {
        let Some(links) = self.doors.sweeps.get(&key) else {
            return;
        };
        for root in links {
            if root.key == key {
                continue;
            }
            let cursor = self
                .cursors
                .entry(session)
                .or_default()
                .entry(root.key)
                .or_insert_with(|| Playback {
                    next: self.chunks.get(&root.key).map_or(0, Vec::len),
                    linked_only: true,
                    ..Playback::default()
                });
            if root.slot < cursor.next {
                cursor.updated_doors.insert(root.slot);
            }
        }
    }
}
