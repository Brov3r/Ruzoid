//! Owner-only medication projection from the verified version-253 save.

use super::{Error, Inventory, Reader};
use crate::vitals::State;

/// Reorders saved history into the owner's initial medication state.
impl Inventory {
    /// Reads the inactive medication fields for a private ID 171 snapshot.
    ///
    /// Retains the saved first-dose delay and initial tablet delta in the save.
    /// The returned state reflects the first inactive character update.
    /// Never send this state to an observer.
    ///
    /// # Errors
    ///
    /// Rejects missing or unsupported history, including active medication,
    /// instead of reporting an inactive owner for an unknown profile.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::Inventory, login::Error, vitals::State};
    /// fn check_owner(save: &Inventory) -> Result<(), Error> {
    ///     assert!(matches!(save.entry_effects()?, State::Effects { pills: 0, .. }));
    ///     Ok(())
    /// }
    /// ```
    pub fn entry_effects(&self) -> Result<State, Error> {
        let [0, fields @ ..] = self.original.body.history.as_slice() else {
            return Err(Error::Field);
        };
        let mut history = Reader(fields);
        let antidepressant = history.number(0.0, 0.0)?;
        // The saved first-dose delay is independent of the runtime delta.
        history.number(-1.0, -1.0)?;
        let beta = [history.number(0.0, 0.0)?, history.number(0.0, 0.0)?];
        let pain = [history.number(0.0, 0.0)?, history.number(0.0, 0.0)?];
        let tablet = history.number(0.0, 0.0)?;
        // The initial delta is cleared on the first update with no active effect.
        history.number(1.0, 1.0)?;
        Ok(State::Effects {
            sleeping: [tablet, 0.0],
            pills: 0,
            beta,
            depression: [antidepressant, 0.0],
            pain,
        })
    }
}
