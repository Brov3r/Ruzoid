//! One-input recipes checked before publication and again at commit.

use super::{Clothing, Connection, Inventory, ItemId, PlayerId, Transfer, replace, reserve};
use anyhow::{Context, ensure};
use protocol::character::Definitions;
use std::{
    hash::{BuildHasher, RandomState},
    time::Duration,
};

/// One immutable handcraft selection, including its resolved output count.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct Recipe {
    /// Verified rule for this recipe key.
    rule: &'static Rule,
    /// Exact registry ID used to select the original ingredient.
    registry: i16,
    /// Server-selected yield shared by the action owner and SQLite worker.
    pub(crate) quantity: u8,
}

/// Eligibility and yield before staging a recipe.
#[derive(Debug, Eq, PartialEq)]
enum Input {
    /// A pristine cotton garment whose yield depends on coverage and tailoring.
    Cotton,
    /// A specific plain input with a fixed output quantity.
    Fixed {
        /// Full type of the required root ingredient.
        kind: &'static str,
        /// Number of individual items produced.
        count: u8,
    },
}

/// One reviewed Build 42.23.0 handcraft rule with no tool requirements.
#[derive(Debug, Eq, PartialEq)]
struct Rule {
    /// Full script identifier from the action's typed recipe field.
    name: &'static str,
    /// Valid input types and yield calculation.
    input: Input,
    /// Short key resolved against the approved catalog for every new instance.
    output: &'static str,
    /// Normal action time before the handcraft multiplier.
    time: u8,
}

/// Rules reviewed against the client's simple and packing recipe declarations.
const RECIPES: &[Rule] = &[
    Rule {
        name: "Base.RipClothing",
        input: Input::Cotton,
        output: "RippedSheets",
        time: 40,
    },
    Rule {
        name: "Base.CraftSheetRope",
        input: Input::Fixed {
            kind: "Base.Sheet",
            count: 1,
        },
        output: "SheetRope",
        time: 50,
    },
    Rule {
        name: "Base.UntieSheetRope",
        input: Input::Fixed {
            kind: "Base.SheetRope",
            count: 1,
        },
        output: "Sheet",
        time: 50,
    },
    Rule {
        name: "Base.OpenBoxOfFishingHooks",
        input: Input::Fixed {
            kind: "Base.FishingHookBox",
            count: 10,
        },
        output: "FishingHook",
        time: 5,
    },
    Rule {
        name: "Base.UnpackBoxOfAdhesiveBandages",
        input: Input::Fixed {
            kind: "Base.AdhesiveBandageBox",
            count: 24,
        },
        output: "Bandaid",
        time: 50,
    },
    Rule {
        name: "Base.UnpackTongueDepressors",
        input: Input::Fixed {
            kind: "Base.TongueDepressorBox",
            count: 20,
        },
        output: "TongueDepressor",
        time: 5,
    },
    Rule {
        name: "Base.OpenBoxOfShotgunShells",
        input: Input::Fixed {
            kind: "Base.ShotgunShellsBox",
            count: 25,
        },
        output: "ShotgunShells",
        time: 15,
    },
];

/// The same recipe checks govern staging and the SQLite worker.
impl Recipe {
    /// Resolves `name` and an owned `input` using the active `definitions`.
    ///
    /// Selects the cotton yield once using the pristine garment's covered part
    /// count and the authenticated Tailoring level in `inventory`. Returns
    /// none if the recipe, ingredient or level is unsupported.
    pub(crate) fn plan(
        name: &str,
        inventory: &Inventory,
        input: ItemId,
        definitions: &Definitions,
    ) -> Option<Self> {
        let rule = RECIPES.iter().find(|rule| rule.name == name)?;
        let ingredient = inventory.get(input)?;
        let registry = ingredient.item().registry;
        let quantity = match rule.input {
            Input::Fixed { kind, count } if ingredient.garment().kind == kind => count,
            Input::Fixed { .. } => return None,
            Input::Cotton => {
                let maximum = *definitions.cotton_parts.get(&registry)?;
                let choices = maximum.checked_sub(1).filter(|&n| n > 0)?;
                let xp = inventory.experience().ok()?;
                let level = xp
                    .levels
                    .into_iter()
                    .find(|(key, _)| key == "Tailoring")
                    .map_or(0, |(_, level)| level);
                let roll = RandomState::new().hash_one(input) % u64::from(choices);
                let base = u8::try_from(roll).ok()?.checked_add(2)?;
                base.saturating_add(u8::try_from(level / 2).ok()?)
                    .min(maximum)
            }
        };
        let recipe = Self {
            rule,
            registry,
            quantity,
        };
        recipe.accepts(inventory, input).then_some(recipe)
    }

    /// Returns the short script name used by the owner's craft history.
    pub(crate) fn key(self) -> &'static str {
        self.rule
            .name
            .strip_prefix("Base.")
            .unwrap_or(self.rule.name)
    }

    /// Returns the short key of each output selected by this recipe.
    pub(crate) fn output(self) -> &'static str {
        self.rule.output
    }

    /// Returns five times the script time at twenty milliseconds per unit.
    pub(crate) fn duration(&self) -> Duration {
        Duration::from_millis(u64::from(self.rule.time) * 100)
    }

    /// Checks that `input` in `inventory` is this exact unequipped root ingredient.
    pub(crate) fn accepts(&self, inventory: &Inventory, input: ItemId) -> bool {
        !inventory.held(input)
            && !inventory.worn(input)
            && inventory
                .get(input)
                .is_some_and(|item| item.item().registry == self.registry)
    }
}

/// Rechecks the staged root replacement for `player` and commits it on `db`.
///
/// The `recipe` consumes `input` from `previous` and appends exactly its
/// declared yield in `next`. Compare the complete result before atomically
/// replacing the character and the instance reservations in world `reset`.
///
/// # Errors
///
/// Rejects substituted, worn or held ingredients, wrong yields, unrelated
/// changes, stale saves, duplicate IDs and SQLite failures without publication.
pub(crate) fn replace_craft(
    db: &mut Connection,
    player: PlayerId,
    reset: i32,
    previous: &Inventory,
    next: &Inventory,
    recipe: Recipe,
    input: ItemId,
) -> anyhow::Result<()> {
    ensure!(recipe.accepts(previous, input), "invalid craft input");
    let mut expected = previous.clone();
    expected.take(input)?;
    let outputs = next
        .items()
        .get(expected.items().len()..)
        .context("missing craft outputs")?;
    ensure!(
        outputs.len() == usize::from(recipe.quantity),
        "incorrect craft yield"
    );
    for output in outputs {
        ensure!(
            output.id() != input
                && output.garment().kind.strip_prefix("Base.") == Some(recipe.output()),
            "incorrect craft output"
        );
        expected.insert(output.clone())?;
    }
    expected.record_craft(recipe.key(), next.hours_survived())?;
    let saved = next.to_character()?;
    ensure!(
        saved == expected.to_character()?,
        "unrelated craft inventory change"
    );
    replace(
        db,
        player,
        reset,
        &previous.to_character()?,
        &saved,
        Some(Transfer::Craft { input, outputs }),
    )
}

/// Reserves all `outputs` and retires the single `input` on `db` in world `reset`.
///
/// # Errors
///
/// The caller rolls back the surrounding transaction on a missing input,
/// a duplicate output anywhere in this world or a failed database operation.
pub(super) fn exchange(
    db: &Connection,
    reset: i32,
    input: ItemId,
    outputs: &[Clothing],
) -> anyhow::Result<()> {
    for output in outputs {
        reserve(db, reset, output.id())?;
    }
    let changed = db
        .prepare_cached("DELETE FROM temp.inventory_ids WHERE reset_id=?1 AND item_id=?2")?
        .execute(rusqlite::params![reset, input.0])?;
    ensure!(changed == 1, "craft input was not reserved");
    Ok(())
}
