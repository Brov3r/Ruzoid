//! Persist an owner injury without replacing newer movement or inventory changes.

use super::{Context, PlayerId, ensure, load_character, params};
use protocol::character::Inventory;
use protocol::equipment::{ApplyBandage, ItemId};
use protocol::objects::Square;
use rusqlite::Transaction;

/// Saves one window injury for `player` in `reset_id` within `tx`.
///
/// The worker checks that `next` differs from `previous` only in one
/// eligible part. Preserve any position checkpoint queued before the
/// window action. The caller commits the pane and injury together.
///
/// # Errors
///
/// Rejects unsupported injuries, unrelated changes, stale owners or SQL
/// failures. The caller must roll back the enclosing transaction on error.
pub(crate) fn save(
    tx: &Transaction<'_>,
    player: PlayerId,
    reset_id: i32,
    previous: &Inventory,
    next: &Inventory,
) -> anyhow::Result<()> {
    let (index, part) = next
        .body_parts()
        .iter()
        .enumerate()
        .zip(previous.body_parts())
        .find_map(|((i, part), old)| (part != old).then_some((i, part)))
        .context("missing window injury")?;
    let shard = part.stitches[0];
    let duration = if shard {
        part.symptoms[6]
    } else {
        part.symptoms[2]
    };
    let expected = previous.with_window_wound(index, shard, duration, part.symptoms[3])?;
    persist(tx, player, reset_id, previous, next, &expected)
}

/// Validates the glass at `square` and saves a shard on `foot` for `player`.
///
/// Compares `next` against the one authorized change from `previous` under
/// `reset_id`. The caller must commit `tx` before publishing the injury.
///
/// # Errors
///
/// Requires rollback on missing glass, stale or altered profiles, unsupported
/// footwear, impossible injuries or database failures.
pub(crate) fn step(
    tx: &Transaction<'_>,
    player: PlayerId,
    reset_id: i32,
    previous: &Inventory,
    next: &Inventory,
    square: Square,
    foot: u8,
) -> anyhow::Result<()> {
    let present: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM smashed_windows
                       WHERE reset_id=?1 AND glass_x=?2 AND glass_y=?3
                       UNION ALL SELECT 1 FROM window_impacts
                       WHERE reset_id=?1 AND target_x=?2 AND target_y=?3 AND clear=1)",
        params![reset_id, square.x, square.y],
        |row| row.get(0),
    )?;
    ensure!(square.z == 0 && present, "missing glass at contact");
    let index = usize::from(foot);
    let part = next
        .body_parts()
        .get(index)
        .context("invalid glass contact")?;
    let expected = previous.with_foot_wound(index, part.symptoms[6], part.symptoms[3])?;
    persist(tx, player, reset_id, previous, next, &expected)
}

/// Retires one rag and persists the approved dressing for `player`.
///
/// The caller commits `tx` in world `reset_id`. Rebuild `next` from
/// `previous` and `request` using the already sampled dressing lifetime.
///
/// # Errors
///
/// Any stale profile, missing reservation, unrelated inventory change or
/// SQL failure requires rollback of the complete transaction.
pub(crate) fn bandage(
    tx: &Transaction<'_>,
    player: PlayerId,
    reset_id: i32,
    previous: &Inventory,
    next: &Inventory,
    request: ApplyBandage,
) -> anyhow::Result<()> {
    let band = next
        .body_parts()
        .get(usize::from(request.part))
        .and_then(|part| part.bandage.as_ref())
        .context("missing proposed dressing")?;
    let expected = previous.with_rag(request, band.life)?;
    persist(tx, player, reset_id, previous, next, &expected)?;
    let retired = tx.execute(
        "DELETE FROM temp.inventory_ids WHERE reset_id=?1 AND item_id=?2",
        params![reset_id, request.item.0],
    )?;
    ensure!(retired == 1, "missing dressing item reservation");
    Ok(())
}

/// Returns `item` to `player` and exposes the retained wound on `part`.
///
/// Reconstructs `next` from `previous` and the supplied new root instance.
/// The caller commits both the reservation and save in `tx` for `reset_id`.
///
/// # Errors
///
/// Rejects a stale character, unrelated changes, invalid dressings, a
/// duplicate instance anywhere in the world or a storage error. The caller
/// must roll back `tx` on any error.
pub(crate) fn save_removal(
    tx: &Transaction<'_>,
    player: PlayerId,
    reset_id: i32,
    previous: &Inventory,
    next: &Inventory,
    part: u8,
    item: ItemId,
) -> anyhow::Result<()> {
    let rag = next.get(item).context("missing returned rag")?;
    let expected = previous.without_rag(part, rag.clone())?;
    persist(tx, player, reset_id, previous, next, &expected)?;
    super::inventory::reserve(tx, reset_id, item)
}

/// Checks the entire proposed `next` profile against `expected` before replacing `previous`.
///
/// # Errors
///
/// Rejects a stale `player`, mismatched `reset_id`, unrelated changes or
/// SQLite failures. The caller retains responsibility for committing `tx`.
fn persist(
    tx: &Transaction<'_>,
    player: PlayerId,
    reset_id: i32,
    previous: &Inventory,
    next: &Inventory,
    expected: &Inventory,
) -> anyhow::Result<()> {
    let mut replacement = next.to_character()?;
    ensure!(
        replacement == expected.to_character()?,
        "wound action changed unrelated character data"
    );
    let stored = load_character(tx, player, reset_id)?.context("missing wound owner")?;
    let original = previous.to_character()?;
    ensure!(
        original.len() == stored.bytes.len()
            && original.get(..10) == stored.bytes.get(..10)
            && original.get(22..) == stored.bytes.get(22..),
        "stale wound owner"
    );
    replacement
        .get_mut(10..22)
        .context("missing wound owner position")?
        .copy_from_slice(
            stored
                .bytes
                .get(10..22)
                .context("missing stored position")?,
        );
    let changed = tx.execute(
        "UPDATE characters SET character=?1 WHERE player_id=?2 AND reset_id=?3
         AND slot=0 AND version=253 AND character=?4 AND created_at=?5",
        params![
            replacement,
            player.0,
            reset_id,
            stored.bytes,
            stored.created_at
        ],
    )?;
    ensure!(changed == 1, "wound owner update conflict");
    Ok(())
}
