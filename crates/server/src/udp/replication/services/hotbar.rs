//! Owner-only recovery of divergent hotbar slots from committed clothing.

use super::*;
use protocol::reference::Value::{Bool, F64, I16, I32, U8, Utf};

/// One confirmed generation's report budget and correction history.
#[derive(Default)]
pub(super) struct Reports {
    /// Limits decoding and private replies independently of timed actions.
    rate: Rate,
    /// Last corrected belt state, cleared when the client agrees.
    corrected: Option<bool>,
}

/// Validates the captured player table in `body` against its owner's `id`.
///
/// Returns whether the complete layout has belt slots. The intermediate
/// left-slot-only report has no final state and returns `None`.
///
/// # Errors
///
/// Rejects foreign identities, extra keys, unknown names, malformed numeric
/// indices and any shape outside the three captured player reports.
fn layout(body: &[u8], id: OnlineId) -> Result<Option<bool>, Error> {
    if !matches!(body.len(), 139 | 164 | 190) {
        return Err(Error::Length);
    }
    let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
    let [
        U8(2),
        I16(player),
        Bool(true),
        I32(5),
        U8(0),
        Utf("hotbar"),
        U8(2),
        I32(count),
        rest @ ..,
    ] = fields.as_slice()
    else {
        return Err(Error::Field);
    };
    if *player != id.0 || !(0..i16::MAX).contains(player) {
        return Err(Error::Index);
    }
    let (keys, result) = match count {
        1 => (1, Some(false)),
        2 => (2, None),
        3 => (3, Some(true)),
        _ => return Err(Error::Field),
    };
    let slots = [
        U8(1),
        F64(1.0),
        U8(0),
        Utf("Back"),
        U8(1),
        F64(2.0),
        U8(0),
        Utf("SmallBeltLeft"),
        U8(1),
        F64(3.0),
        U8(0),
        Utf("SmallBeltRight"),
    ];
    let expected = slots.get(..keys * 4).ok_or(Error::Length)?;
    let tail = rest.strip_prefix(expected).ok_or(Error::Field)?;
    // Validate the four numeric entries but never use their values as game state.
    if !matches!(
        tail,
        [
            U8(0),
            Utf("strengthUpTimer"),
            U8(1),
            F64(_),
            U8(0),
            Utf("strengthMod"),
            U8(1),
            F64(_),
            U8(0),
            Utf("fitnessUpTimer"),
            U8(1),
            F64(_),
            U8(0),
            Utf("fitnessMod"),
            U8(1),
            F64(_),
        ]
    ) {
        return Err(Error::Field);
    }
    Ok(result)
}

/// Checks a local UI projection without importing mod data.
impl Presence {
    /// Replays the committed clothing pair privately on a complete divergence in `body`.
    ///
    /// An inventory transaction in `pending` suppresses the check until commit.
    ///
    /// # Errors
    ///
    /// Reports an expired generation, exhausted rate, invalid report or lack
    /// of room for both corrections. No partial correction is sent.
    pub(super) fn hotbar_report(&mut self, body: &[u8], pending: bool) -> Result<(), Error> {
        if self.changes.is_none() || !self.mailbox.hotbar.rate.admit(6) {
            return Err(Error::Index);
        }
        let (_, inventory) = self.inventory.as_ref().ok_or(Error::Index)?;
        let Some(reported) = layout(body, self.id)? else {
            return Ok(());
        };
        if pending {
            return Ok(());
        }
        let belt = inventory
            .worn_items()
            .any(|item| item.garment().kind == "Base.Belt2" && !inventory.held(item.id()));
        if reported == belt {
            self.mailbox.hotbar.corrected = None;
        } else if self.mailbox.hotbar.corrected != Some(belt) {
            self.mailbox.restore_layers(inventory, self.id)?;
            self.mailbox.hotbar.corrected = Some(belt);
        }
        Ok(())
    }
}
