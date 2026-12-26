//! Public texture symbols in Build 42.23.0 world map messages.
//!
//! The caller resolves the authenticated account and checks the requested
//! texture against the supported client definitions before publication.
//!
//! # Examples
//!
//! ```
//! use protocol::symbols::{Operation, Request, SymbolId, withdrawal};
//! let body = [0x86, 0, 119, 6, 0, 0, 0, 17];
//! let request = Request::decode(&body)?;
//! assert_eq!(request.operation, Operation::Private(SymbolId(17)));
//! assert_eq!(withdrawal(SymbolId(17), true)?, body);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::{
    create::Reader,
    login::{Error, take},
    world::Writer,
};

/// Positive server-assigned symbol key. See the [example](crate::symbols).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SymbolId(
    /// Signed wire integer. Zero is reserved for unassigned client additions.
    pub i32,
);

/// Immutable request identity without editable appearance or network data.
///
/// See the [example](crate::symbols).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// Share a new public icon with the current account as author.
    Add,
    /// Change the appearance or location of an owned icon.
    Edit(
        /// Previously assigned key.
        SymbolId,
    ),
    /// Remove the public and local copy.
    Remove(
        /// Previously assigned key.
        SymbolId,
    ),
    /// Withdraw the public copy and retain the author's local copy.
    Private(
        /// Previously assigned key.
        SymbolId,
    ),
}

/// Validated fixed-layout texture fields with optional zoom bounds.
///
/// Both views borrow the original message or persisted fields. See [Request].
#[derive(Clone, Copy)]
pub struct Icon<'a> {
    /// Complete icon fields without command, user data or network metadata.
    fields: &'a [u8],
    /// Checked texture name at the tail of the record.
    name: &'a str,
}

/// Validates the texture before retaining its exact floating-point representation.
impl<'a> Icon<'a> {
    /// Reads `fields` through the final texture identifier, without allocating.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::symbols::{Icon, SymbolId};
    /// let mut fields = vec![0; 16];
    /// fields.extend(1.0_f32.to_be_bytes());
    /// fields.extend([0,0,0,0, 255,0,0,255,1,3, 0,1,b'X']);
    /// let icon = Icon::read(&fields)?;
    /// assert_eq!(icon.name(), "X");
    /// assert_eq!(icon.publish(SymbolId(1), "Ann", false)?.len(), 49);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Rejects truncated, excessive or nonfinite fields, unsupported flag bits,
    /// inverted zoom ranges and identifiers outside the basic texture alphabet.
    pub fn read(fields: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader(fields);
        for _ in 0..2 {
            if r.number(0.0, 65536.0)? >= 65536.0 {
                return Err(Error::Field);
            }
        }
        r.number(0.0, 1.0)?;
        r.number(0.0, 1.0)?;
        r.number(0.01, 10.0)?;
        if r.number(0.0, 360.0)? >= 360.0 {
            return Err(Error::Field);
        }
        r.bytes(4)?;
        let [collide, flags] = take(&mut r.0)?;
        if collide > 1 || flags > 15 {
            return Err(Error::Field);
        }
        let min = if flags & 4 != 0 {
            r.number(0.0, 24.0)?
        } else {
            0.0
        };
        if flags & 8 != 0 {
            r.number(min, 24.0)?;
        }
        let name = r.text()?;
        if !r.0.is_empty()
            || !(1..=32).contains(&name.len())
            || !name.bytes().all(|v| v.is_ascii_alphanumeric())
        {
            return Err(Error::Field);
        }
        Ok(Self { fields, name })
    }

    /// Returns the texture identifier for catalog checks. See [Icon::read].
    pub fn name(self) -> &'a str {
        self.name
    }

    /// Borrows only the validated appearance fields. See [Icon::read].
    pub fn fields(self) -> &'a [u8] {
        self.fields
    }

    /// Builds an authoritative addition or, when `modified`, a replacement.
    ///
    /// Both forms use the committed `id` and authenticated `author`. See [Icon::read].
    ///
    /// # Errors
    ///
    /// Rejects invalid IDs, blank names, controls and excessive UTF lengths.
    pub fn publish(self, id: SymbolId, author: &str, modified: bool) -> Result<Vec<u8>, Error> {
        if id.0 <= 0
            || author.trim().is_empty()
            || author.len() > 128
            || author.chars().any(char::is_control)
        {
            return Err(Error::Field);
        }
        let mut w = Writer(vec![0x86, 0, 119, if modified { 5 } else { 3 }, 0]);
        if modified {
            w.int(id.0);
        }
        w.int(id.0);
        w.utf(author)?;
        w.0.push(1);
        if !modified {
            w.0.push(1);
        }
        w.0.extend_from_slice(self.fields);
        Ok(w.0)
    }
}

/// A checked client request borrowing its identifier and appearance from the body.
///
/// See the [example](crate::symbols).
pub struct Request<'a> {
    /// Command and target key.
    pub operation: Operation,
    /// Claimed account name, present only for a new public share.
    pub author: Option<&'a str>,
    /// Complete geometry and display data on additions and modifications.
    pub icon: Option<Icon<'a>>,
}

/// Decoding is independent of account, permissions and durable assignment.
impl<'a> Request<'a> {
    /// Reads one complete client `body`. See the [example](crate::symbols).
    ///
    /// # Errors
    ///
    /// Rejects private or restricted audiences, fonts, text symbols, invalid IDs,
    /// unknown commands, malformed metadata, trailing data and invalid icon fields.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let [0x86, 0, 119, command @ (3..=6), tail @ ..] = body else {
            return Err(Error::Field);
        };
        if body.len() > 224 {
            return Err(Error::Length);
        }
        let mut r = Reader(tail);
        if matches!(command, 3 | 5) && take::<1>(&mut r.0)? != [0] {
            return Err(Error::Field);
        }
        let id = SymbolId(r.int()?);
        if *command == 3 {
            let name = r.text()?;
            if id.0 != 0
                || name.trim().is_empty()
                || name.len() > 128
                || take::<2>(&mut r.0)? != [1, 1]
            {
                return Err(Error::Field);
            }
            return Ok(Self {
                operation: Operation::Add,
                author: Some(name),
                icon: Some(Icon::read(r.0)?),
            });
        }
        if id.0 <= 0 {
            return Err(Error::Index);
        }
        let (operation, icon) = match command {
            4 if r.0.is_empty() => (Operation::Remove(id), None),
            5 => (Operation::Edit(id), Some(Icon::read(r.0)?)),
            6 if r.0.is_empty() => (Operation::Private(id), None),
            _ => return Err(Error::Field),
        };
        Ok(Self {
            operation,
            author: None,
            icon,
        })
    }
}

/// Withdraws `id`, keeping the author's local copy only when `private`.
///
/// See the [example](crate::symbols).
///
/// # Errors
///
/// Rejects a nonpositive ID before writing a command.
pub fn withdrawal(id: SymbolId, private: bool) -> Result<Vec<u8>, Error> {
    if id.0 <= 0 {
        return Err(Error::Index);
    }
    let mut w = Writer(vec![0x86, 0, 119, if private { 6 } else { 4 }]);
    w.int(id.0);
    Ok(w.0)
}
