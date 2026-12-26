//! Source-derived Build 42.23.0 layouts and narrow fixture-backed readers.
//!
//! Use [validate] when a routing decision needs no values. The general
//! decoder also exposes fields in packet-page order to offline tests and
//! narrowly scoped handlers. A parsed message grants no authority.
//! Only known layouts are accepted. Nested player strikes require their
//! parent envelope. The maximum envelope is one MiB and the maximum field
//! count is 65,536. These are local resource limits.
//!
//! # Examples
//!
//! ```
//! use protocol::reference::{decode, encode, Direction, Value};
//! let bytes = encode(212, Direction::Server, &[Value::I32(10), Value::I32(20)])?;
//! assert_eq!(bytes, [0x86, 0, 212, 0, 0, 0, 10, 0, 0, 0, 20]);
//! assert!(matches!(decode(&bytes, Direction::Server)?.as_slice(),
//!     [Value::I32(10), Value::I32(20)]));
//! # Ok::<(), protocol::reference::Error>(())
//! ```

mod community;
mod entities;
mod fields;
mod items;
pub mod remote;
mod simulation;

/// Reads the two captured bare-hand shove reports for a known player.
pub use simulation::empty_shove;

/// Local bound on the complete unfragmented game message in bytes.
const MAX_BYTES: usize = 1 << 20;
/// Local bound on field expansion during validation and decoding.
const MAX_FIELDS: usize = 1 << 16;

/// Sender of the envelope. See the [module example](crate::reference).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Direction {
    /// Local client sending to the server.
    Client,
    /// Server sending to a connecting or active client.
    Server,
}

/// A single wire field borrowed from one message. See the [module example](crate::reference).
///
/// Strings include their byte length implicitly. Explicit lengths of binary
/// blocks and list counts remain separate fields. Values can hold secrets,
/// so this type deliberately has no debug formatter.
#[derive(Clone, Copy, PartialEq)]
pub enum Value<'a> {
    /// Unsigned integer occupying 8 bits.
    U8(
        /// Original numeric value.
        u8,
    ),
    /// Signed integer occupying 8 bits.
    I8(
        /// Original numeric value.
        i8,
    ),
    /// Signed integer occupying 16 bits.
    I16(
        /// Original numeric value.
        i16,
    ),
    /// Unsigned integer occupying 16 bits.
    U16(
        /// Original numeric value.
        u16,
    ),
    /// Signed integer occupying 32 bits.
    I32(
        /// Original numeric value.
        i32,
    ),
    /// Signed integer occupying 64 bits.
    I64(
        /// Original numeric value.
        i64,
    ),
    /// Finite floating point number occupying 32 bits.
    F32(
        /// Original numeric value.
        f32,
    ),
    /// Finite floating point number occupying 64 bits.
    F64(
        /// Original numeric value.
        f64,
    ),
    /// A one-byte flag.
    Bool(
        /// False is zero and true is one.
        bool,
    ),
    /// UTF-8 bytes with a nonnegative signed two-byte length.
    Utf(
        /// Text without the length prefix.
        &'a str,
    ),
    /// A block with a size determined by the containing layout.
    Bytes(
        /// Borrowed bytes without padding.
        &'a [u8],
    ),
}

/// Failure while reading or constructing a source-derived layout. See the [module example](crate::reference).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The ID or selected variant is outside this codec.
    #[error("unsupported reference layout")]
    Unsupported,
    /// The caller supplied the wrong sender for a known layout.
    #[error("unexpected packet direction")]
    Direction,
    /// A field has an invalid value, type or relationship to another field.
    #[error("invalid reference field")]
    Field,
    /// The input is truncated, exceeds a bound or has trailing data.
    #[error("invalid reference length")]
    Length,
}

/// Reads a complete game `body` sent in `direction`.
///
/// Returns one ordered vector of typed fields borrowing text and binary
/// blocks from `body`. A header-only message returns an empty vector.
/// See the [module example](crate::reference).
///
/// # Errors
///
/// Rejects unknown layouts, wrong senders, malformed values, size limit
/// violations, truncation and trailing bytes. No partial fields escape.
pub fn decode(body: &[u8], direction: Direction) -> Result<Vec<Value<'_>>, Error> {
    read(body, direction, true)
}

/// Checks a complete source-derived `body` from `direction` without collecting fields.
///
/// The byte and field limits are identical to [decode]. Layout validation
/// never authorizes or applies an operation.
///
/// # Errors
///
/// Rejects unsupported forms, invalid senders, malformed values, truncation,
/// excessive counts and trailing data.
///
/// # Examples
///
/// ```
/// use protocol::reference::{Direction, validate};
/// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
///     "/tests/fixtures/vehicles/link-release.bin"));
/// validate(body, Direction::Client)?;
/// assert!(validate(body, Direction::Server).is_err());
/// # Ok::<(), protocol::reference::Error>(())
/// ```
pub fn validate(body: &[u8], direction: Direction) -> Result<(), Error> {
    read(body, direction, false).map(drop)
}

/// Parses `body` from `direction` and retains its fields only when `collect` is true.
///
/// # Errors
///
/// Reports layout and framing violations under the same limits in both modes.
fn read(body: &[u8], direction: Direction, collect: bool) -> Result<Vec<Value<'_>>, Error> {
    let [0x86, hi, lo, payload @ ..] = body else {
        return Err(Error::Field);
    };
    if body.len() > MAX_BYTES {
        return Err(Error::Length);
    }
    let id = u16::from_be_bytes([*hi, *lo]);
    let mut c = Cursor {
        rest: payload,
        fields: Vec::new(),
        collect,
        remaining_fields: MAX_FIELDS,
    };
    match id {
        11
        | 29
        | 30
        | 32
        | 33
        | 37
        | 46
        | 47
        | 77
        | 79
        | 91
        | 92
        | 98
        | 112
        | 148
        | 166
        | 173
        | 175
        | 224..=226
        | 230..=234
        | 236
        | 237
        | 239..=241
        | 247
        | 248
        | 256
        | 258
        | 267
        | 281..=284
        | 286
        | 299
        | 305
            if direction != Direction::Client =>
        {
            return Err(Error::Direction);
        }
        12
        | 20
        | 22
        | 31
        | 34
        | 40
        | 44
        | 48..=50
        | 53
        | 54
        | 59
        | 64
        | 66
        | 67
        | 69
        | 70
        | 73
        | 74
        | 80
        | 84..=86
        | 88
        | 93
        | 99
        | 101
        | 103
        | 104
        | 108
        | 111
        | 114
        | 115
        | 127
        | 128
        | 131
        | 135
        | 138
        | 150
        | 151
        | 160..=162
        | 176
        | 181
        | 182
        | 185
        | 188..=190
        | 193
        | 200
        | 202
        | 203
        | 206
        | 212
        | 215
        | 219
        | 220
        | 228
        | 235
        | 268
        | 271
        | 276
        | 278
        | 288
        | 296
        | 298
        | 302
        | 303
            if direction != Direction::Server =>
        {
            return Err(Error::Direction);
        }
        0..=87 => entities::layout(id, direction, &mut c)?,
        88..=151 => items::layout(id, direction, &mut c)?,
        152..=219 => simulation::layout(id, direction, &mut c)?,
        220..=305 => community::layout(id, direction, &mut c)?,
        _ => return Err(Error::Unsupported),
    }
    if c.remaining() != 0 {
        return Err(Error::Length);
    }
    Ok(c.fields)
}

/// Builds a complete message with game ordinal `id` for the sender `direction`.
///
/// The exact sequence of `fields` must match the selected variant including
/// count fields and all conditional branches. This uses [`decode`] as the
/// shared validator, so a different grouping of identical bytes cannot pass.
/// See the [module example](crate::reference).
///
/// # Errors
///
/// Returns the same errors as [`decode`], plus a field error for inconsistent
/// types. Discards the entire output on failure.
pub fn encode(id: u16, direction: Direction, fields: &[Value<'_>]) -> Result<Vec<u8>, Error> {
    if fields.len() > MAX_FIELDS {
        return Err(Error::Length);
    }
    let mut out = vec![0x86];
    out.extend(id.to_be_bytes());
    for field in fields {
        match field {
            Value::U8(v) => out.extend(v.to_be_bytes()),
            Value::I8(v) => out.extend(v.to_be_bytes()),
            Value::I16(v) => out.extend(v.to_be_bytes()),
            Value::U16(v) => out.extend(v.to_be_bytes()),
            Value::I32(v) => out.extend(v.to_be_bytes()),
            Value::I64(v) => out.extend(v.to_be_bytes()),
            Value::F32(v) => out.extend(v.to_be_bytes()),
            Value::F64(v) => out.extend(v.to_be_bytes()),
            Value::Bool(v) => out.push(u8::from(*v)),
            Value::Utf(v) => {
                out.extend(
                    i16::try_from(v.len())
                        .map_err(|_| Error::Length)?
                        .to_be_bytes(),
                );
                out.extend_from_slice(v.as_bytes());
            }
            Value::Bytes(v) => {
                if v.len() > MAX_BYTES.saturating_sub(out.len()) {
                    return Err(Error::Length);
                }
                out.extend_from_slice(v);
            }
        }
        if out.len() > MAX_BYTES {
            return Err(Error::Length);
        }
    }
    if decode(&out, direction)? != fields {
        return Err(Error::Field);
    }
    Ok(out)
}

/// A bounded reader over the remaining payload of one envelope.
struct Cursor<'a> {
    /// Bytes not yet consumed by the layout.
    rest: &'a [u8],
    /// Validated fields in wire order borrowing from the original input.
    fields: Vec<Value<'a>>,
    /// False for allocation-free structural validation.
    collect: bool,
    /// Field budget shared across all nested layouts.
    remaining_fields: usize,
}

/// Primitive big-endian reads shared across the reference layouts.
impl<'a> Cursor<'a> {
    /// Returns the number of unconsumed bytes.
    fn remaining(&self) -> usize {
        self.rest.len()
    }

    /// Takes the next `n` bytes without interpreting them.
    ///
    /// # Errors
    ///
    /// Rejects a short input before advancing the cursor.
    fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (head, rest) = self.rest.split_at_checked(n).ok_or(Error::Length)?;
        self.rest = rest;
        Ok(head)
    }

    /// Records `field` for the caller.
    ///
    /// # Errors
    ///
    /// Rejects excessive expansion before growing the vector.
    fn push(&mut self, field: Value<'a>) -> Result<(), Error> {
        self.remaining_fields = self.remaining_fields.checked_sub(1).ok_or(Error::Length)?;
        if self.collect {
            self.fields.push(field);
        }
        Ok(())
    }

    /// Reads and records one `u8`.
    ///
    /// # Errors
    ///
    /// Rejects short input and excessive field counts.
    fn u8(&mut self) -> Result<u8, Error> {
        let v = u8::from_be_bytes(self.take(1)?.try_into().map_err(|_| Error::Length)?);

        self.push(Value::U8(v))?;
        Ok(v)
    }

    /// Reads and records one `i8`.
    ///
    /// # Errors
    ///
    /// Rejects short input and excessive field counts.
    fn i8(&mut self) -> Result<i8, Error> {
        let v = i8::from_be_bytes(self.take(1)?.try_into().map_err(|_| Error::Length)?);

        self.push(Value::I8(v))?;
        Ok(v)
    }

    /// Reads and records one `i16`.
    ///
    /// # Errors
    ///
    /// Rejects short input and excessive field counts.
    fn i16(&mut self) -> Result<i16, Error> {
        let v = i16::from_be_bytes(self.take(2)?.try_into().map_err(|_| Error::Length)?);

        self.push(Value::I16(v))?;
        Ok(v)
    }

    /// Reads and records one `u16`.
    ///
    /// # Errors
    ///
    /// Rejects short input and excessive field counts.
    fn u16(&mut self) -> Result<u16, Error> {
        let v = u16::from_be_bytes(self.take(2)?.try_into().map_err(|_| Error::Length)?);

        self.push(Value::U16(v))?;
        Ok(v)
    }

    /// Reads and records one `i32`.
    ///
    /// # Errors
    ///
    /// Rejects short input and excessive field counts.
    fn i32(&mut self) -> Result<i32, Error> {
        let v = i32::from_be_bytes(self.take(4)?.try_into().map_err(|_| Error::Length)?);

        self.push(Value::I32(v))?;
        Ok(v)
    }

    /// Reads and records one `i64`.
    ///
    /// # Errors
    ///
    /// Rejects short input and excessive field counts.
    fn i64(&mut self) -> Result<i64, Error> {
        let v = i64::from_be_bytes(self.take(8)?.try_into().map_err(|_| Error::Length)?);

        self.push(Value::I64(v))?;
        Ok(v)
    }

    /// Reads and records one `f32`.
    ///
    /// # Errors
    ///
    /// Rejects short input, non-finite numbers and excessive field counts.
    fn f32(&mut self) -> Result<f32, Error> {
        let v = f32::from_be_bytes(self.take(4)?.try_into().map_err(|_| Error::Length)?);
        if !v.is_finite() {
            return Err(Error::Field);
        }
        self.push(Value::F32(v))?;
        Ok(v)
    }

    /// Reads and records one `f64`.
    ///
    /// # Errors
    ///
    /// Rejects short input, non-finite numbers and excessive field counts.
    fn f64(&mut self) -> Result<f64, Error> {
        let v = f64::from_be_bytes(self.take(8)?.try_into().map_err(|_| Error::Length)?);
        if !v.is_finite() {
            return Err(Error::Field);
        }
        self.push(Value::F64(v))?;
        Ok(v)
    }

    /// Reads one canonical boolean.
    ///
    /// # Errors
    ///
    /// Rejects missing or noncanonical flags and excessive field counts.
    fn boolean(&mut self) -> Result<bool, Error> {
        let flag = match self.take(1)? {
            [0] => false,
            [1] => true,
            _ => return Err(Error::Field),
        };
        self.push(Value::Bool(flag))?;
        Ok(flag)
    }

    /// Reads one length-prefixed UTF-8 string borrowing its payload.
    ///
    /// # Errors
    ///
    /// Rejects truncation, invalid UTF-8 and excessive field counts.
    fn utf(&mut self) -> Result<&'a str, Error> {
        let n = i16::from_be_bytes(self.take(2)?.try_into().map_err(|_| Error::Length)?);
        let s = std::str::from_utf8(self.take(usize::try_from(n).map_err(|_| Error::Length)?)?)
            .map_err(|_| Error::Field)?;
        self.push(Value::Utf(s))?;
        Ok(s)
    }

    /// Borrows and records a binary block of exactly `size` bytes.
    ///
    /// # Errors
    ///
    /// Rejects short input and excessive field counts.
    fn bytes(&mut self, size: usize) -> Result<&'a [u8], Error> {
        let data = self.take(size)?;
        self.push(Value::Bytes(data))?;
        Ok(data)
    }
}
