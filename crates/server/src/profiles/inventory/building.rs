//! Durable construction, demolition and board changes on the SQLite owner.
//!
//! The key is the physical square. A board on the far side of an opening
//! can belong to a different chunk than its supporting object.

use super::{
    PlayerId,
    inventory::{reserve, write_inventory},
};
use anyhow::{Context, ensure};
use protocol::{character::Inventory, equipment::ItemId};
use rusqlite::{Connection, Row, TransactionBehavior, params};
use world::geometry::{
    edits::{Record, Shape},
    structures,
};

/// Maximum number of changed physical squares retained per world reset.
pub(crate) const LIMIT: usize = 65_536;

/// Interprets an exact 0 or 1 at `column` of `row`.
///
/// # Errors
///
/// Rejects a missing, noninteger or noncanonical flag.
fn flag(row: &Row<'_>, column: usize) -> anyhow::Result<bool> {
    let value: u8 = row.get(column)?;
    ensure!(value <= 1, "invalid building flag in column {column}");
    Ok(value == 1)
}

/// Reconstructs the supporting edge from one physical `row`.
///
/// # Errors
///
/// Rejects inconsistent shape columns, impossible host positions, stale
/// ordinals, invalid health or a missing map binding.
fn read(row: &Row<'_>) -> anyhow::Result<Record> {
    let x = i32::from(row.get::<_, u16>(0)?);
    let y = i32::from(row.get::<_, u16>(1)?);
    let z = i32::from(row.get::<_, i8>(2)?);
    let index = row.get(3)?;
    let north = flag(row, 4)?;
    let kind: u8 = row.get(5)?;
    let level: u8 = row.get(6)?;
    let health: i32 = row.get(7)?;
    let opposite = flag(row, 8)?;
    let planks = [row.get(9)?, row.get(10)?, row.get(11)?, row.get(12)?];
    let shape = match kind {
        0 if !opposite && level == 0 && health == 0 && planks == [0; 4] => Shape::Removed,
        1 if !opposite && planks == [0; 4] => Shape::Wall { level, health },
        2 if level == 0 && health == 0 => Shape::Boards { opposite, planks },
        _ => anyhow::bail!("inconsistent construction payload at {x},{y},{z}"),
    };
    // Both horizontal coordinates were bounded to u16 before this shift.
    let host = [
        x + i32::from(opposite && !north),
        y + i32::from(opposite && north),
        z,
    ];
    let record = Record {
        host,
        index,
        north,
        shape,
    };
    ensure!(
        record.valid() && record.square() == [x, y, z],
        "invalid construction at {host:?}, index {index}"
    );
    Ok(record)
}

/// Initializes storage on `db` and restores all checked edits for `reset`.
///
/// # Errors
///
/// Fails before publishing any entries on duplicate physical squares,
/// over-capacity worlds, invalid geometry or SQL errors. An initially
/// absent empty table can remain after a failed startup.
pub(crate) fn load(db: &Connection, reset: i32) -> anyhow::Result<Vec<Record>> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS building_edits (
             reset_id INTEGER NOT NULL,
             x INTEGER NOT NULL CHECK(x BETWEEN 0 AND 65535),
             y INTEGER NOT NULL CHECK(y BETWEEN 0 AND 65535),
             z INTEGER NOT NULL CHECK(z BETWEEN -32 AND 31),
             object_index INTEGER NOT NULL CHECK(object_index BETWEEN 0 AND 126),
             north INTEGER NOT NULL CHECK(north IN (0,1)),
             kind INTEGER NOT NULL CHECK(kind BETWEEN 0 AND 2),
             level INTEGER NOT NULL CHECK(level BETWEEN 0 AND 3),
             health INTEGER NOT NULL CHECK(health>=0),
             opposite INTEGER NOT NULL CHECK(opposite IN (0,1)),
             first_board INTEGER NOT NULL,
             second_board INTEGER NOT NULL,
             third_board INTEGER NOT NULL,
             fourth_board INTEGER NOT NULL,
             PRIMARY KEY(reset_id,x,y,z)
         ) STRICT, WITHOUT ROWID;",
    )?;
    let mut statement = db.prepare(
        "SELECT x,y,z,object_index,north,kind,level,health,opposite,
                first_board,second_board,third_board,fourth_board
         FROM building_edits WHERE reset_id=?1 ORDER BY x,y,z LIMIT ?2",
    )?;
    let mut rows = statement.query(params![reset, i64::try_from(LIMIT)? + 1])?;
    let mut result = Vec::new();
    let mut previous = None;
    while let Some(row) = rows.next()? {
        ensure!(
            result.len() < LIMIT,
            "too many building edits for reset {reset}"
        );
        let record = read(row)?;
        ensure!(
            previous != Some(record.square()),
            "duplicate physical construction square"
        );
        previous = Some(record.square());
        result.push(record);
    }
    if !result.is_empty() {
        let overlaps:bool=db.query_row(
            "SELECT EXISTS(SELECT 1 FROM building_edits e
             WHERE e.reset_id=?1 AND (
              EXISTS(SELECT 1 FROM floor_drops f WHERE f.reset_id=e.reset_id AND (f.x,f.y,f.z)=(e.x,e.y,e.z))
              OR EXISTS(SELECT 1 FROM cartons c WHERE c.reset_id=e.reset_id AND (c.x,c.y,c.z)=(e.x,e.y,e.z))))",
            [reset],|row| row.get(0))?;
        ensure!(
            !overlaps,
            "construction overlaps a floor item or placed carton"
        );
    }
    Ok(result)
}

/// Inserts a new `record` into `db` for `reset`, or compares and removes it.
///
/// With `insert` false every stored field must match the old snapshot.
/// A subsequent insertion must claim an unoccupied primary key.
///
/// # Errors
///
/// Propagates conflicting or failed writes. The enclosing transaction
/// must roll back a removal if any following operation fails.
fn apply(db: &Connection, reset: i32, record: Record, insert: bool) -> anyhow::Result<()> {
    let [x, y, z] = record.square();
    let (kind, level, health, opposite, [a, b, c, d]) = match record.shape {
        Shape::Removed => (0, 0, 0, false, [0; 4]),
        Shape::Wall { level, health } => (1, level, health, false, [0; 4]),
        Shape::Boards { opposite, planks } => (2, 0, 0, opposite, planks),
    };
    let sql = if insert {
        "INSERT INTO building_edits
            (reset_id,x,y,z,object_index,north,kind,level,health,opposite,
             first_board,second_board,third_board,fourth_board)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)"
    } else {
        "DELETE FROM building_edits
         WHERE reset_id=?1 AND x=?2 AND y=?3 AND z=?4 AND object_index=?5
         AND north=?6 AND kind=?7 AND level=?8 AND health=?9 AND opposite=?10
         AND first_board=?11 AND second_board=?12 AND third_board=?13 AND fourth_board=?14"
    };
    let changed = db.prepare_cached(sql)?.execute(params![
        reset,
        x,
        y,
        z,
        record.index,
        record.north,
        kind,
        level,
        health,
        opposite,
        a,
        b,
        c,
        d
    ])?;
    ensure!(changed == 1, "building state changed at {x},{y},{z}");
    Ok(())
}

/// A validated tick decision and the inventory identities it exchanges.
pub(crate) struct Edit {
    /// Expected previous absolute state at the physical square.
    pub(crate) before: Option<Record>,
    /// Replacement or absence when the original terrain is restored.
    pub(crate) after: Option<Record>,
    /// Exact root instances to retire on a successful placement.
    pub(crate) consumed: Vec<ItemId>,
    /// Newly assigned board instance on a successful removal.
    pub(crate) returned: Option<ItemId>,
}

/// Independent storage checks before publication by the world owner.
impl Edit {
    /// Derives the required plank and nail counts and the single-board refund.
    ///
    /// Both snapshots have already passed the absolute geometry and physical
    /// key checks. An upgrade retains the edge. Stacked planks form a prefix
    /// that can only grow or shrink at its outer end.
    ///
    /// # Errors
    ///
    /// Rejects reorientation, bypassed demolition, invalid upgrade order,
    /// restoring a demolished base wall and changes to an earlier board.
    fn exchange(&self) -> anyhow::Result<([usize; 2], bool)> {
        if let (Some(a), Some(b)) = (self.before, self.after) {
            ensure!(
                (a.host, a.index, a.north) == (b.host, b.index, b.north),
                "construction target changed"
            );
        }
        let empty_floor = || {
            self.after
                .or(self.before)
                .is_some_and(|row| structures::only_floor(row.host))
        };
        let (old, new) = match (
            self.before.map(|row| row.shape),
            self.after.map(|row| row.shape),
        ) {
            (None | Some(Shape::Wall { .. }), Some(Shape::Removed)) => return Ok(([0, 0], false)),
            (Some(Shape::Wall { .. }), None) if empty_floor() => return Ok(([0, 0], false)),
            (None, Some(Shape::Wall { level: 0, .. })) if empty_floor() => {
                return Ok(([2, 2], false));
            }
            (Some(Shape::Removed), Some(Shape::Wall { level: 0, .. })) => {
                return Ok(([2, 2], false));
            }
            (Some(Shape::Wall { level: a, .. }), Some(Shape::Wall { level: b, .. })) if b > a => {
                return Ok(([2, 4], false));
            }
            (None, Some(Shape::Boards { planks, .. })) => ([0; 4], planks),
            (Some(Shape::Boards { planks, .. }), None) => (planks, [0; 4]),
            (Some(Shape::Boards { planks: a, .. }), Some(Shape::Boards { planks: b, .. })) => {
                (a, b)
            }
            _ => anyhow::bail!("invalid construction transition"),
        };
        let before = old.iter().take_while(|&&hp| hp > 0).count();
        let after = new.iter().take_while(|&&hp| hp > 0).count();
        let common = before.min(after);
        ensure!(
            before.abs_diff(after) == 1 && old.get(..common) == new.get(..common),
            "invalid board stack transition"
        );
        Ok(if after > before {
            ([1, 2], false)
        } else {
            ([0, 0], true)
        })
    }

    /// Verifies the exact root item changes from `previous` to `next`.
    ///
    /// Skill progress and tool checks belong to the simulation. All unchanged
    /// items, including nested contents and equipment, must survive verbatim.
    ///
    /// # Errors
    ///
    /// Rejects missing or reused IDs, substituted materials, hidden changes,
    /// unrelated equipment swaps and invalid output items.
    fn check_items(&self, previous: &Inventory, next: &Inventory) -> anyhow::Result<()> {
        let ([wood, nails], refund) = self.exchange()?;
        ensure!(
            self.consumed.len() == wood + nails && self.returned.is_some() == refund,
            "unexpected construction cost or refund"
        );
        let mut expected = previous.clone();
        let mut planks = 0;
        for &id in &self.consumed {
            ensure!(!expected.worn(id), "cannot consume a worn material");
            let input = expected.take(id)?;
            ensure!(
                !input.is_bag() && matches!(input.garment().kind, "Base.Plank" | "Base.Nails"),
                "invalid building material"
            );
            planks += usize::from(input.garment().kind == "Base.Plank");
        }
        ensure!(planks == wood, "wrong construction materials");
        if let Some(id) = self.returned {
            let board = next.get(id).context("missing returned board")?;
            ensure!(
                !board.is_bag() && board.garment().kind == "Base.Plank",
                "invalid returned board"
            );
            expected.insert(board.clone())?;
        }
        ensure!(
            expected.hand_ids() == next.hand_ids()
                && expected
                    .items()
                    .iter()
                    .map(|item| (item.record(), expected.worn(item.id())))
                    .eq(next
                        .items()
                        .iter()
                        .map(|item| (item.record(), next.worn(item.id())))),
            "unexpected construction inventory change"
        );
        Ok(())
    }

    /// Commits this edit to `db` for `player` in the active `reset`.
    ///
    /// Compares the physical slot and `previous` profile, preserves the
    /// latest position checkpoint and installs `next` in one immediate
    /// transaction together with the item reservations and map change.
    ///
    /// # Errors
    ///
    /// Rejects invalid geometry, stale or mismatched snapshots, excessive
    /// edits, item conflicts and storage failures without partial writes.
    pub(crate) fn commit(
        &self,
        db: &mut Connection,
        player: PlayerId,
        reset: i32,
        previous: &Inventory,
        next: &Inventory,
    ) -> anyhow::Result<()> {
        let target = self
            .after
            .or(self.before)
            .context("missing building change")?;
        ensure!(
            self.before != self.after
                && self
                    .before
                    .into_iter()
                    .chain(self.after)
                    .all(|row| row.valid() && row.square() == target.square()),
            "invalid construction change"
        );
        self.check_items(previous, next)?;
        let original = previous.to_character()?;
        let replacement = next.to_character()?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let [x, y, z] = target.square();
        let occupied: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM floor_drops WHERE reset_id=?1 AND (x,y,z)=(?2,?3,?4))
              OR EXISTS(SELECT 1 FROM cartons WHERE reset_id=?1 AND (x,y,z)=(?2,?3,?4))",
            params![reset, x, y, z],
            |row| row.get(0),
        )?;
        ensure!(!occupied, "construction slot already occupied");
        if let Some(before) = self.before {
            apply(&tx, reset, before, false)?;
        } else {
            let count: i64 = tx.query_row(
                "SELECT count(*) FROM building_edits WHERE reset_id=?1",
                [reset],
                |row| row.get(0),
            )?;
            ensure!(count < i64::try_from(LIMIT)?, "construction limit reached");
        }
        if let Some(after) = self.after {
            apply(&tx, reset, after, true)?;
        }
        write_inventory(&tx, player, reset, &original, &replacement)?;
        for id in &self.consumed {
            let changed = tx
                .prepare_cached("DELETE FROM temp.inventory_ids WHERE reset_id=?1 AND item_id=?2")?
                .execute(params![reset, id.0])?;
            ensure!(changed == 1, "missing building material reservation");
        }
        if let Some(id) = self.returned {
            reserve(&tx, reset, id)?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../../tests/unit/profiles/inventory/building.rs"]
mod tests;
