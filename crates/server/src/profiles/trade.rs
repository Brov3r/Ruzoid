//! Atomic ownership changes and durable itemized exchange history.

use super::{Connection, PlayerId, ensure, inventory::write_inventory, params};
use protocol::{
    character::{Clothing, Inventory},
    login::Error,
};
use rusqlite::TransactionBehavior;

/// Installs the journal on `db` without requiring a live account for historical entries.
///
/// # Errors
///
/// Propagates incompatible schemas or storage failures before admission begins.
pub(super) fn initialize(db: &Connection) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS trade_history (
            id INTEGER PRIMARY KEY,
            completed_at INTEGER NOT NULL DEFAULT (unixepoch()),
            reset_id INTEGER NOT NULL,
            first_player INTEGER NOT NULL,
            second_player INTEGER NOT NULL CHECK(second_player<>first_player)
        ) STRICT;
        CREATE TABLE IF NOT EXISTS trade_items (
            trade_id INTEGER NOT NULL REFERENCES trade_history(id),
            source_id INTEGER NOT NULL,
            destination_id INTEGER NOT NULL CHECK(destination_id<>source_id),
            item_id INTEGER NOT NULL CHECK(item_id>0),
            registry_id INTEGER NOT NULL,
            type_name TEXT NOT NULL,
            PRIMARY KEY(trade_id,item_id)
        ) STRICT;",
    )?;
    db.prepare(
        "SELECT id,completed_at,reset_id,first_player,second_player FROM trade_history LIMIT 0",
    )?;
    db.prepare("SELECT trade_id,source_id,destination_id,item_id,registry_id,type_name FROM trade_items LIMIT 0")?;
    Ok(())
}

/// One owner's checked replacement and the instances leaving this inventory.
pub(crate) struct Transfer {
    /// Persistent account owning the character slot.
    pub(crate) player: PlayerId,
    /// Expected version-253 inventory before the exchange.
    before: Vec<u8>,
    /// Complete replacement checked for size before the decision.
    after: Vec<u8>,
    /// Tick-owned snapshot to publish only after both writes succeed.
    pub(crate) next: Inventory,
    /// Owned instances in the order selected by this participant.
    outgoing: Vec<Clothing>,
}

/// Prepares both replacement inventories from one pair of immutable offers.
impl Transfer {
    /// Prepares changes for `owners` and their corresponding `offers` in the same order.
    ///
    /// # Errors
    ///
    /// Rejects a repeated owner, empty exchange, changed item, container,
    /// equipment, duplicate ID or either inventory exceeding the save limits.
    pub(crate) fn pair(
        owners: [&(PlayerId, Inventory); 2],
        offers: [&[Clothing]; 2],
    ) -> Result<[Self; 2], Error> {
        let [(first, a), (second, b)] = owners;
        let [left, right] = offers;
        if first == second || (left.is_empty() && right.is_empty()) {
            return Err(Error::Field);
        }
        let prepare =
            |player, previous: &Inventory, outgoing: &[Clothing], incoming: &[Clothing]| {
                let mut next = previous.clone();
                for item in outgoing {
                    let id = item.id();
                    if item.is_bag()
                        || item.carton_sprite().is_some()
                        || previous.held(id)
                        || previous.worn(id)
                        || next.take(id)?.record() != item.record()
                    {
                        return Err(Error::Field);
                    }
                }
                for item in incoming {
                    if previous.get(item.id()).is_some() {
                        return Err(Error::Field);
                    }
                    next.insert(item.clone())?;
                }
                Ok(Self {
                    player,
                    before: previous.to_character()?,
                    after: next.to_character()?,
                    next,
                    outgoing: outgoing.to_vec(),
                })
            };
        Ok([
            prepare(*first, a, left, right)?,
            prepare(*second, b, right, left)?,
        ])
    }

    /// Lists only instance IDs and catalog names for the structured completion log.
    fn summary(&self) -> Vec<(i32, &str)> {
        self.outgoing
            .iter()
            .map(|item| (item.id().0, item.garment().kind))
            .collect()
    }
}

/// Commits `pair` under world `reset` on the database worker's `db`.
///
/// The instance reservation set is unchanged. Ownership, both snapshots and
/// every item in the history either commit together or all remain unchanged.
///
/// # Errors
///
/// Returns a stale inventory, constraint or storage failure without logging success.
pub(crate) fn commit(db: &mut Connection, reset: i32, pair: &[Transfer; 2]) -> anyhow::Result<()> {
    let [first, second] = pair;
    ensure!(first.player != second.player, "duplicate trade owner");
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    for change in pair {
        write_inventory(&tx, change.player, reset, &change.before, &change.after)?;
    }
    tx.execute(
        "INSERT INTO trade_history(reset_id,first_player,second_player) VALUES (?1,?2,?3)",
        params![reset, first.player.0, second.player.0],
    )?;
    let trade_id = tx.last_insert_rowid();
    for (sender, recipient) in [(first, second), (second, first)] {
        for item in &sender.outgoing {
            tx.execute("INSERT INTO trade_items(trade_id,source_id,destination_id,item_id,registry_id,type_name)
                VALUES (?1,?2,?3,?4,?5,?6)",
                params![trade_id,sender.player.0,recipient.player.0,item.id().0,item.item().registry,item.garment().kind])?;
        }
    }
    tx.commit()?;
    tracing::info!(
        trade_id,reset_id=reset,first_player_id=first.player.0,second_player_id=second.player.0,
        items_first_to_second=?first.summary(),items_second_to_first=?second.summary(),
        "trade completed"
    );
    Ok(())
}
