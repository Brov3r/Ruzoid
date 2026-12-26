//! Strict network-table subset for one inventory ingredient with no bench.

use super::*;

/// Timed-action constructor registered by the client for hand crafting.
pub(super) const KIND: &str = "ISHandcraftAction";

/// Consumes one informational container from `r` without resolving its contents.
///
/// # Errors
///
/// Rejects foreign inventory slots, unsupported locations, invalid coordinates
/// or indices and excessive floor searches. No container becomes accessible.
fn search(r: &mut Reader<'_>) -> Result<(), Error> {
    check(byte(r)? == 9)?;
    match r.0.first() {
        Some(0) => {
            // Undefined is only a search hint. It cannot identify an input.
            byte(r)?;
        }
        Some(8) => {
            byte(r)?;
            actor(r, Source::Client)?;
            item_id(r)?;
        }
        Some(9) => {
            byte(r)?;
            square(r)?;
            let count = byte(r)?;
            if count > 9 {
                return Err(Error::Length);
            }
            for _ in 0..count {
                check((0..65536).contains(&r.int()?) && (0..65536).contains(&r.int()?))?;
            }
        }
        Some(4 | 7) => {
            container(r, Source::Client)?;
        }
        _ => return Err(Error::Unsupported),
    }
    Ok(())
}

/// Reads the sole item in a typed list from `r` after tag 26.
///
/// # Errors
///
/// Rejects multiple or missing items, non-inventory references and invalid IDs.
fn ingredient(r: &mut Reader<'_>) -> Result<ItemId, Error> {
    check(r.int()? == 1 && byte(r)? == 6)?;
    check(container(r, Source::Client)? == Container::Inventory(Actor::Primary))?;
    item_id(r)
}

/// Reads ordered arguments for `action` from `r` and returns the claimed actor and intent.
///
/// The recipe key borrows the envelope for `'a`. No client-provided count
/// controls allocation and the two nested lists cannot recurse.
///
/// # Errors
///
/// Rejects unsupported keys, tags, lengths, player references, ingredients,
/// workstations or ratios. The caller must enforce the message boundary.
pub(super) fn arguments<'a>(
    r: &mut Reader<'a>,
    action: ActionId,
) -> Result<(OnlineId, Handcraft<'a>), Error> {
    check(r.int()? == 10)?;
    argument(r, "character", 8)?;
    let player = OnlineId(short(r)?);
    check((0..1024).contains(&player.0) && byte(r)? == 0)?;
    argument(r, "craftRecipe", 25)?;
    let recipe = r.text()?;
    check(recipe.strip_prefix("Base.").is_some_and(|key| {
        !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    }))?;
    argument(r, "containers", 26)?;
    let count = usize::try_from(r.int()?).map_err(|_| Error::Length)?;
    if count > LIST_LIMIT {
        return Err(Error::Length);
    }
    for _ in 0..count {
        search(r)?;
    }
    check(byte(r)? == 1 && r.text()? == "isoObject")?;
    match byte(r)? {
        27 => {}
        7 => {
            check(byte(r)? == 1)?;
            index(r)?;
            square(r)?;
        }
        _ => return Err(Error::Unsupported),
    }
    argument(r, "craftBench", 27)?;
    argument(r, "manualInputs", 4)?;
    check(r.int()? == 1 && byte(r)? == 2 && take(&mut r.0)? == 0.0_f64.to_be_bytes())?;
    check(byte(r)? == 26)?;
    let item = ingredient(r)?;
    argument(r, "items", 26)?;
    check(item == ingredient(r)?)?;
    argument(r, "recipeItem", 27)?;
    argument(r, "variableInputRatio", 2)?;
    check(take(&mut r.0)? == 1.0_f64.to_be_bytes())?;
    argument(r, "eatPercentage", 2)?;
    check(take(&mut r.0)? == 0.0_f64.to_be_bytes())?;
    Ok((
        player,
        Handcraft {
            action,
            recipe,
            item,
        },
    ))
}

/// Resolves only the authenticated player's primary slot.
impl<'a> Handcraft<'a> {
    /// Decodes a complete ID 122 `body` for `player`, borrowing the recipe key for `'a`.
    ///
    /// The caller checks recipe eligibility, actual input type, ownership
    /// and capacity. No output, duration or inventory state comes from the client.
    ///
    /// # Errors
    ///
    /// Rejects oversized or malformed messages, unknown argument variants,
    /// mismatched actors, invalid references, inconsistent inputs or trailing data.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Error, Handcraft, ItemId}};
    /// fn requested_input(body: &[u8], actor: OnlineId) -> Result<ItemId, Error> {
    ///     Ok(Handcraft::decode(body, actor)?.item)
    /// }
    /// ```
    pub fn decode(body: &'a [u8], player: OnlineId) -> Result<Self, Error> {
        if body.len() > LIMIT {
            return Err(Error::Length);
        }
        let [0x86, 0, 122, id @ 1..=255, 1, 0, 0, args @ ..] = body else {
            return Err(Error::Message);
        };
        let mut r = Reader(args);
        check(r.text()? == KIND && r.text()?.is_empty())?;
        let (sender, request) = arguments(&mut r, ActionId(*id))?;
        check(sender == player && r.0.is_empty())?;
        Ok(request)
    }
}
