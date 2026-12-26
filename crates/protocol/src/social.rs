//! Build 42 chat channels, player groups, trade requests, support and radio updates.
//!
//! The caller owns membership, permissions, routing and persistence. Decoding
//! never authenticates a claimed name. Each codec handles one game envelope.
//!
//! # Examples
//!
//! ```
//! use protocol::{login::Error, social::{self, ChatId, Kind, Request}};
//! let id = ChatId(0);
//! let join = social::join(id, Kind::General, None)?;
//! let incoming = [0x86, 1, 16, 0, 0, 0, 0, 0, 1, b'A', 0, 2, b'H', b'i', 0];
//! let request = Request::decode(&incoming, |key| (key == id).then_some(Kind::General))?;
//! if let Request::Chat { id, kind, author: "A", text } = request {
//!     let recipient = social::message(id, kind, "A", text)?;
//!     assert_eq!(recipient.len(), 15);
//! }
//! # Ok::<(), Error>(())
//! ```

use crate::{
    connected::OnlineId,
    create::Reader,
    login::{Error, take},
    world::Writer,
};

mod chat;
mod community;
mod radio;

/// Channel identities, memberships and text delivery. See [the example](crate::social).
pub use chat::{ChatId, Kind, join, message};
/// Faction and support records. See [Invitation] and [tickets].
pub use community::{Invitation, Tag, Ticket, TicketId, faction, tickets, trade_offer};
/// Radio announcements, routes and device updates. See [Routing] and [Wave].
pub use radio::{Route, Routing, Wave, equipped, power, radio_switch};

/// One checked client envelope borrowing its strings from the input.
///
/// The lifetime `'a` ends when the caller releases the reassembled body.
/// See the [module example](crate::social).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Request<'a> {
    /// Player-authored text in an existing channel.
    Chat {
        /// Server-assigned channel used by the sender.
        id: ChatId,
        /// Authoritative channel type returned by the lookup.
        kind: Kind,
        /// Claimed author to check against the sending session.
        author: &'a str,
        /// Message text with whitespace preserved.
        text: &'a str,
    },
    /// Request a new private conversation.
    StartWhisper {
        /// Claimed initiating account.
        author: &'a str,
        /// Requested destination account.
        recipient: &'a str,
    },
    /// Create a new group after checking eligibility and name availability.
    CreateFaction {
        /// Requested group title.
        title: &'a str,
        /// Claimed founding account.
        owner: &'a str,
    },
    /// Set a faction tag after checking ownership.
    ChangeTag {
        /// Existing faction title.
        title: &'a str,
        /// New display tag and packed color.
        tag: Tag<'a>,
    },
    /// Invite a player to a faction.
    Invite(
        /// Requested invitation, pending permission checks.
        Invitation<'a>,
    ),
    /// Accept an outstanding faction invitation.
    Accept(
        /// Invitation to match against the server's pending records.
        Invitation<'a>,
    ),
    /// Submit a new support ticket.
    AddTicket {
        /// Claimed author, superseded by the authenticated account.
        author: &'a str,
        /// Ticket contents.
        text: &'a str,
    },
    /// Request a support ticket listing.
    ViewTickets {
        /// Optional filter, overridden for users without staff permissions.
        author: Option<&'a str>,
    },
    /// Ask another player to trade from the primary local slot.
    Trade {
        /// Online destination to resolve before recording an invitation.
        destination: OnlineId,
    },
    /// Report closure of the trading window without changing inventory.
    CloseTrade {
        /// Online destination to match against the proposed or active pair.
        destination: OnlineId,
    },
    /// Subscribe to a station.
    Listen {
        /// Positive station frequency from the client.
        channel: i32,
        /// True for television and false for radio.
        tv: bool,
    },
    /// Update voice routing information.
    Radio(
        /// Bounded list of reported devices.
        Routing,
    ),
}

/// Complete-envelope parsing without allocating from untrusted sizes.
impl<'a> Request<'a> {
    /// Decodes `body` and resolves chat IDs through `channel` for text messages.
    ///
    /// Supply a lookup returning the kind of a channel available to the sender
    /// or `None` if it is unavailable. The lookup is called at most once.
    /// The caller checks all claimed identities and permissions before acting.
    /// See the [module example](crate::social).
    ///
    /// # Errors
    ///
    /// Rejects unrecognized or incomplete envelopes, trailing bytes, unknown
    /// channels, unsupported variants, malformed fields and oversized strings.
    pub fn decode(
        body: &'a [u8],
        channel: impl FnOnce(ChatId) -> Option<Kind>,
    ) -> Result<Self, Error> {
        let [0x86, hi, lo, fields @ ..] = body else {
            return Err(Error::Message);
        };
        let code = u16::from_be_bytes([*hi, *lo]);
        let mut r = Reader(fields);
        let request = match code {
            272 => {
                let id = ChatId(r.int()?);
                if id.0 < 0 {
                    return Err(Error::Index);
                }
                let kind = channel(id).ok_or(Error::Index)?;
                let author = name(&mut r)?;
                let text = text(&mut r)?;
                match kind {
                    Kind::General => require(&mut r, 0)?,
                    Kind::Server | Kind::Radio => return Err(Error::Message),
                    Kind::Whisper | Kind::Say | Kind::Shout | Kind::Faction | Kind::Admin => {}
                }
                Self::Chat {
                    id,
                    kind,
                    author,
                    text,
                }
            }
            274 => Self::StartWhisper {
                author: name(&mut r)?,
                recipient: name(&mut r)?,
            },
            252 => Self::CreateFaction {
                title: community::title(name(&mut r)?)?,
                owner: name(&mut r)?,
            },
            249 => {
                let title = community::title(name(&mut r)?)?;
                require(&mut r, 1)?;
                let tag = Tag {
                    text: community::tag_text(name(&mut r)?)?,
                    color: u32::from_be_bytes(take(&mut r.0)?),
                };
                Self::ChangeTag { title, tag }
            }
            245 | 246 => {
                let invitation = Invitation {
                    title: community::title(name(&mut r)?)?,
                    host: name(&mut r)?,
                    recipient: name(&mut r)?,
                };
                if code == 246 {
                    require(&mut r, 1)?;
                    Self::Accept(invitation)
                } else {
                    Self::Invite(invitation)
                }
            }
            255 => {
                let author = name(&mut r)?;
                let text = text(&mut r)?;
                if r.int()? != -1 {
                    return Err(Error::Field);
                }
                Self::AddTicket { author, text }
            }
            257 => {
                let value = r.text()?;
                Self::ViewTickets {
                    author: if value.is_empty() {
                        None
                    } else {
                        Some(checked(value, 256)?)
                    },
                }
            }
            261 | 266 => {
                // The first short is a local slot. It can equal the destination's
                // online number even when the players are distinct.
                if take(&mut r.0)? != [0, 0] {
                    return Err(Error::Index);
                }
                let destination = OnlineId(i16::from_be_bytes(take(&mut r.0)?));
                if !(0..=1023).contains(&destination.0) {
                    return Err(Error::Index);
                }
                if code == 261 {
                    Self::Trade { destination }
                } else {
                    require(&mut r, 0)?;
                    Self::CloseTrade { destination }
                }
            }
            293 => {
                let channel = r.int()?;
                if channel <= 0 {
                    return Err(Error::Field);
                }
                require(&mut r, 1)?;
                let tv = match take(&mut r.0)? {
                    [0] => false,
                    [1] => true,
                    _ => return Err(Error::Field),
                };
                Self::Listen { channel, tv }
            }
            297 => Self::Radio(Routing::read(&mut r)?),
            _ => return Err(Error::Message),
        };
        if !r.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(request)
    }
}

/// Allocates the game prefix and big-endian `code` for one outgoing message.
fn envelope(code: u16) -> Writer {
    let mut w = Writer(vec![0x86]);
    w.0.extend(code.to_be_bytes());
    w
}

/// Consumes one required `value` from `r`.
///
/// # Errors
///
/// Rejects a missing flag or any value except the supported one.
fn require(r: &mut Reader<'_>, value: u8) -> Result<(), Error> {
    if take(&mut r.0)? != [value] {
        return Err(Error::Field);
    }
    Ok(())
}

/// Returns the original `value` bounded by `limit` UTF-8 bytes.
///
/// # Errors
///
/// Rejects empty, blank, oversized or control-bearing strings.
fn checked(value: &str, limit: usize) -> Result<&str, Error> {
    if value.len() > limit || value.trim().is_empty() || value.chars().any(char::is_control) {
        return Err(Error::Field);
    }
    Ok(value)
}

/// Reads a nonblank name from `r` with the lifetime of the source envelope.
///
/// # Errors
///
/// Rejects missing or invalid UTF-8 and names over 256 bytes.
fn name<'a>(r: &mut Reader<'a>) -> Result<&'a str, Error> {
    checked(r.text()?, 256)
}

/// Borrows a message from `r` under Ruzoid's local 2048-byte text cap.
///
/// # Errors
///
/// Rejects missing, invalid, oversized, blank or control-bearing text.
fn text<'a>(r: &mut Reader<'a>) -> Result<&'a str, Error> {
    let size = r.count(2048)?;
    checked(
        str::from_utf8(r.bytes(size)?).map_err(|_| Error::Field)?,
        2048,
    )
}
