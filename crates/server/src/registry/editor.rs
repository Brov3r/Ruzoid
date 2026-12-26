//! Catalog-backed character choices shared by admission and profile recovery.

use anyhow::{Context, ensure};
use protocol::character::{Benefits, Definitions};
use rusqlite::Connection;
use std::collections::{HashMap, HashSet};

/// Eligibility of one profession or trait, independent of its skill effects.
struct Choice {
    /// Available points for a profession or points consumed by a chosen trait.
    cost: i16,
    /// Whether this trait must come from another selection.
    automatic: bool,
    /// Whether the current multiplayer rules disable this trait.
    disabled: bool,
    /// Additional traits required in the submitted list.
    grants: Vec<String>,
    /// Incompatible trait IDs, including those granted by a profession.
    excludes: Vec<String>,
}

/// Validated editor rules for the current Build 42 sandbox defaults.
pub(crate) struct Editor {
    /// Available professions and their starting budgets.
    professions: HashMap<String, Choice>,
    /// Both selectable and automatically granted traits.
    traits: HashMap<String, Choice>,
}

/// Loads the choices once and checks complete character designs without I/O.
impl Editor {
    /// Reads `catalog` and populates the starting benefits in `definitions`.
    ///
    /// Skill keys are case-sensitive. Attribute order in a JSON object is not
    /// a save format, so use a stable lexical order within each boost map.
    ///
    /// # Errors
    ///
    /// Reports invalid rows, incompatible build counts or dangling links.
    /// Discard the partially populated definitions on failure.
    pub(super) fn load(
        catalog: &Connection,
        definitions: &mut Definitions,
    ) -> anyhow::Result<Self> {
        let skills = catalog
            .prepare("SELECT name FROM catalog WHERE kind='perk' AND properties->>'role'='skill'")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<HashSet<String>, _>>()?;
        ensure!(skills.len() == 35, "unexpected Build 42.23.0 skill count");
        let mut choices = catalog.prepare(
            "SELECT kind,name,properties,properties->>'Cost',
                    properties->>'IsProfessionTrait',properties->>'DisabledInMultiplayer'
             FROM catalog WHERE kind IN ('character_profession','character_trait')",
        )?;
        let mut boosts =
            catalog.prepare("SELECT key,value FROM json_each(?,'$.XPBoosts') ORDER BY key")?;
        let mut strings = catalog.prepare("SELECT value FROM json_each(?,?) ORDER BY key")?;
        let mut rows = choices.query([])?;
        let mut editor = Self {
            professions: HashMap::new(),
            traits: HashMap::new(),
        };
        while let Some(row) = rows.next()? {
            let kind: String = row.get(0)?;
            let name: String = row.get(1)?;
            let properties = row.get_ref(2)?.as_str()?;
            let is_trait = kind == "character_trait";
            let mut list = |path: &str| {
                strings
                    .query_map([properties, path], |entry| entry.get(0))?
                    .collect::<rusqlite::Result<Vec<String>>>()
            };
            let rule = Choice {
                cost: row.get(3)?,
                automatic: is_trait && row.get(4)?,
                disabled: is_trait
                    && (row.get(5)?
                        || matches!(
                            name.as_str(),
                            "base:insomniac" | "base:needslesssleep" | "base:needsmoresleep"
                        )),
                grants: list("$.GrantedTraits")?,
                excludes: list("$.MutuallyExclusiveTraits")?,
            };
            let benefits = Benefits {
                boosts: boosts
                    .query_map([properties], |entry| Ok((entry.get(0)?, entry.get(1)?)))?
                    .collect::<rusqlite::Result<_>>()?,
                recipes: list("$.GrantedRecipes")?,
            };
            for (perk, change) in &benefits.boosts {
                ensure!(
                    skills.contains(perk) && (-10..=10).contains(change),
                    "invalid starting skill {perk} for {name}"
                );
            }
            let (rules, effects) = if is_trait {
                (&mut editor.traits, &mut definitions.traits)
            } else {
                (&mut editor.professions, &mut definitions.professions)
            };
            ensure!(
                rules.insert(name.clone(), rule).is_none(),
                "duplicate {kind} {name}"
            );
            effects.insert(name, benefits);
        }
        ensure!(
            editor.professions.len() == 25
                && editor.traits.len() == 97
                && editor.professions.contains_key("base:unemployed"),
            "incomplete Build 42.23.0 editor"
        );
        for (name, rule) in editor.professions.iter().chain(&editor.traits) {
            for grant in &rule.grants {
                let target = editor
                    .traits
                    .get(grant)
                    .with_context(|| format!("unknown grant {grant} for {name}"))?;
                ensure!(
                    target.automatic && target.grants.is_empty(),
                    "invalid grant {grant} for {name}"
                );
            }
            for other in &rule.excludes {
                ensure!(
                    editor.traits.contains_key(other),
                    "unknown exclusion {other} for {name}"
                );
            }
        }
        Ok(editor)
    }

    /// Checks the `profession` budget and the complete distinct list of `traits`.
    ///
    /// Both wire and saved decoders already bound the list to 64 and reject
    /// duplicates. A granted trait must appear exactly once regardless of order.
    /// Current sandbox defaults supply no bonus points or negative-trait penalty.
    pub(crate) fn allows(&self, profession: &str, traits: &[&str]) -> bool {
        let Some(job) = self.professions.get(profession) else {
            return false;
        };
        let mut points = i32::from(job.cost);
        let mut granted = HashSet::new();
        granted.extend(job.grants.iter().map(String::as_str));
        let mut automatic = HashSet::new();
        for &name in traits {
            let Some(rule) = self.traits.get(name) else {
                return false;
            };
            if rule.disabled || rule.excludes.iter().any(|id| traits.contains(&id.as_str())) {
                return false;
            }
            if rule.automatic {
                automatic.insert(name);
            } else if rule.cost == 0 {
                return false;
            } else {
                points -= i32::from(rule.cost);
                granted.extend(rule.grants.iter().map(String::as_str));
            }
        }
        points >= 0 && granted == automatic
    }
}
