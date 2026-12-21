//! Initial terrain for a world without saved chunk overrides.
//!
//! # Examples
//!
//! ```
//! use protocol::terrain::Request;
//! let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/zip-one.bin"));
//! let request = Request::decode(body)?;
//! assert_eq!(request.reply().map(|bytes| bytes.len()), Some(12));
//! # Ok::<(), protocol::login::Error>(())
//! ```
use crate::login::Error;

/// A checked client request borrowing its record list. See the [module example](crate::terrain).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request<'a>(
    /// Exact-length input validated by [Self::decode].
    Kind<'a>,
);

/// Fields remaining after the game header has been consumed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind<'a> {
    /// Full indoor region state, empty for an unmodified world.
    Regions,
    /// Numbered chunk records, exactly twenty bytes each.
    Chunks(
        /// Original network-order count and records.
        &'a [u8],
    ),
    /// Client finished loading the main player.
    Done,
}

/// Decoding and corresponding base-world replies.
impl<'a> Request<'a> {
    /// Checks one complete game `body` without allocating. See [crate::terrain].
    ///
    /// The local bound of 256 chunks permits coalesced requests while keeping
    /// the complete response under two large-MTU datagrams.
    ///
    /// # Errors
    ///
    /// Rejects truncated, oversized or unknown messages, invalid counts,
    /// negative request IDs and CRCs beyond the unsigned 32-bit range.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        Ok(Self(match body {
            [0x86, 0, 194] => Kind::Regions,
            [0x86, 0, 41, payload @ ..] => {
                let (count, records) = payload.split_first_chunk().ok_or(Error::Length)?;
                let n = usize::try_from(i32::from_be_bytes(*count)).map_err(|_| Error::Length)?;
                if !(1..=256).contains(&n) || records.len() != 20 * n {
                    return Err(Error::Length);
                }
                for rec in records.as_chunks::<20>().0 {
                    if !matches!(rec.first(), Some(0..=127)) || rec.get(12..16) != Some(&[0; 4]) {
                        return Err(Error::Field);
                    }
                }
                Kind::Chunks(payload)
            }
            [0x86, 0, 3, ms @ ..] if ms.len() == 8 && matches!(ms.first(), Some(0..=127)) => {
                Kind::Done
            }
            _ => return Err(Error::Message),
        }))
    }

    /// Returns whether this request requires an ordered completion reply. See [crate::terrain].
    pub fn done(&self) -> bool {
        matches!(self.0, Kind::Done)
    }

    /// Returns whether the request contains a chunk list. See [crate::terrain].
    pub fn chunks(&self) -> bool {
        matches!(self.0, Kind::Chunks(_))
    }

    /// Returns an owned reply or `None` for an empty indoor region set.
    ///
    /// A world without saved edits uses local base terrain and preserves
    /// the client's own cache. See the [module example](crate::terrain).
    pub fn reply(&self) -> Option<Vec<u8>> {
        match self.0 {
            Kind::Regions => None,
            Kind::Done => Some(vec![0x86, 0, 3, 0, 0, 0, 0, 0, 0, 0, 0]),
            Kind::Chunks(payload) => {
                let (count, records) = payload.split_at_checked(4)?;
                let mut out = Vec::with_capacity(7 + records.len() / 4);
                out.extend([0x86, 0, 42]);
                out.extend(count);
                for rec in records.as_chunks::<20>().0 {
                    out.extend(rec.get(..4)?);
                    out.push(1);
                }
                Some(out)
            }
        }
    }
}
