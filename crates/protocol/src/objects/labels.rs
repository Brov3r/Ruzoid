//! Strict, non-executable container labels for game ID 146.

use super::{Error, Object, Reader, Square, Writer, take};

/// Only this ordinary table key may be carried in a carton rename.
const KEY: &str = "cardboardbox_customContainerName";

/// A label for the first compartment of a cardboard box.
///
/// The label borrows UTF-8 data from the envelope for `'a`. The caller must
/// resolve the object against a current, authorized carton before use.
///
/// # Examples
///
/// ```
/// use protocol::objects::{CartonName, Object, Square};
/// let label = CartonName {
///     object: Object { square: Square { x: 10, y: 11, z: 0 }, index: 1 },
///     name: "Tools",
/// };
/// assert_eq!(CartonName::decode(&label.encode()?)?, label);
/// # Ok::<(), protocol::login::Error>(())
/// ```
#[derive(Clone, Copy, Eq, PartialEq, Debug)]
pub struct CartonName<'a> {
    /// Claimed parent in the current square object list.
    pub object: Object,
    /// User-visible label, with no scripting, markup or control codes.
    pub name: &'a str,
}

/// A single allowed key, value and compartment. See [`CartonName`].
impl<'a> CartonName<'a> {
    /// Checks the index and server text limits independently of the tile.
    ///
    /// # Errors
    ///
    /// Rejects negative indices, blank or padded names, more than 64 bytes
    /// and characters other than letters, digits, spaces, hyphens and underscores.
    fn validate(self) -> Result<(), Error> {
        if self.object.index < 0
            || !(1..=64).contains(&self.name.len())
            || self.name.trim() != self.name
            || !self
                .name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        {
            return Err(Error::Field);
        }
        Ok(())
    }

    /// Borrows the label from a complete `body` without loading a script table.
    ///
    /// # Errors
    ///
    /// Rejects malformed or extra fields, invalid tiles, names, unsupported
    /// container references and any additional table key.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader(
            body.strip_prefix(&[0x86, 0, 146, 4])
                .ok_or(Error::Message)?,
        );
        let object = Object {
            square: Square::read(&mut r)?,
            index: i16::from_be_bytes(take(&mut r.0)?),
        };
        if take::<2>(&mut r.0)? != [0, 0]
            || r.int()? != 1
            || take::<1>(&mut r.0)? != [0]
            || r.text()? != KEY
            || take::<1>(&mut r.0)? != [0]
        {
            return Err(Error::Field);
        }
        let proposal = Self {
            object,
            name: r.text()?,
        };
        proposal.validate()?;
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(proposal)
    }

    /// Rebuilds the agreed label envelope without copying any client table.
    ///
    /// # Errors
    ///
    /// Rejects an invalid tile, object index or label.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let mut w = Writer(vec![0x86, 0, 146, 4]);
        self.object.square.write(&mut w)?;
        w.0.extend(self.object.index.to_be_bytes());
        w.0.extend([0, 0]);
        w.int(1);
        w.0.push(0);
        w.utf(KEY)?;
        w.0.push(0);
        w.utf(self.name)?;
        Ok(w.0)
    }
}
