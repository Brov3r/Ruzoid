//! Cooperative slot recovery, safety, medical consent and zombie references.
//!
//! Client slots and online identities occupy different namespaces. The
//! caller must authorize each operation against live world membership.
//! The wire codec neither grants consent nor assigns simulation authority.
//!
//! # Examples
//!
//! Validate an examination request and address it to its original target
//! after resolving the sender's active character.
//!
//! ```
//! use protocol::{connected::OnlineId, cooperative::{Medical, Packet}};
//! let body = [0x86, 0, 35, 0, 0, 0, 4];
//! let (request, target) = Medical::decode(&body)?;
//! assert_eq!(request, Medical::Request);
//! let delivery = request.encode(OnlineId(8), target)?;
//! assert_eq!(Packet::decode_server(&delivery)?.encode()?, delivery);
//! # Ok::<(), protocol::cooperative::Error>(())
//! ```

use crate::{connected::OnlineId, create::Reader, login::take};

/// Maximum number of zombie references retained in one message.
const MAX_ZOMBIES: usize = 1024;

/// Structural errors without player data. See the [module example](crate::cooperative).
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Wrong envelope or unsupported direction.
    #[error("unexpected cooperative message")]
    Message,
    /// Missing bytes, trailing data or excessive count.
    #[error("invalid cooperative message length")]
    Length,
    /// Invalid actor, coordinate, boolean or timer.
    #[error("invalid cooperative field")]
    Field,
}

/// Returns success for a valid field `condition`.
///
/// # Errors
///
/// Returns a generic field error for invalid values.
fn check(condition: bool) -> Result<(), Error> {
    if condition { Ok(()) } else { Err(Error::Field) }
}

/// Validates the range of an online identity `id` and returns it.
///
/// # Errors
///
/// Rejects a negative or unaddressable player.
fn online(id: i16) -> Result<OnlineId, Error> {
    check((0..1024).contains(&id))?;
    Ok(OnlineId(id))
}

/// Request or consent for a medical check. See the [module example](crate::cooperative).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Medical {
    /// Request permission to examine a nearby character.
    Request,
    /// Accept an outstanding request from another character.
    Accept,
}

/// Medical message handling with explicit sender resolution.
impl Medical {
    /// Returns the request kind and intended online destination from client `body`.
    ///
    /// The sender is always local slot zero. Resolve it before comparing
    /// online identities. See the [module example](crate::cooperative).
    ///
    /// # Errors
    ///
    /// Rejects inconsistent lengths, other messages or slots and invalid targets.
    pub fn decode(body: &[u8]) -> Result<(Self, OnlineId), Error> {
        let (kind, slot, target) = medical_fields(body)?;
        check(slot == 0)?;
        Ok((kind, target))
    }

    /// Builds the observer message from resolved `sender` and `target`.
    ///
    /// The caller checks proximity and pending consent before reliable
    /// unordered delivery. See the [module example](crate::cooperative).
    ///
    /// # Errors
    ///
    /// Rejects invalid OnlineIDs and self-targeted actions.
    pub fn encode(self, sender: OnlineId, target: OnlineId) -> Result<[u8; 7], Error> {
        check(sender != target)?;
        let [a, b] = online(sender.0)?.0.to_be_bytes();
        let [c, d] = online(target.0)?.0.to_be_bytes();
        Ok([0x86, 0, self.code(), a, b, c, d])
    }

    /// Returns the one-byte low part of this game's message ID.
    fn code(self) -> u8 {
        match self {
            Self::Request => 35,
            Self::Accept => 36,
        }
    }
}

/// Returns medical kind, unresolved sender and online destination from `body`.
///
/// # Errors
///
/// Rejects other envelopes, invalid sizes and invalid destinations.
fn medical_fields(body: &[u8]) -> Result<(Medical, i16, OnlineId), Error> {
    let [0x86, 0, kind, tail @ ..] = body else {
        return Err(Error::Message);
    };
    let kind = match kind {
        35 => Medical::Request,
        36 => Medical::Accept,
        _ => return Err(Error::Message),
    };
    let &[a, b, c, d] = tail else {
        return Err(Error::Length);
    };
    Ok((
        kind,
        i16::from_be_bytes([a, b]),
        online(i16::from_be_bytes([c, d]))?,
    ))
}

/// A nonnegative zombie identity. See the [module example](crate::cooperative).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ZombieId(
    /// Signed wire value, checked on encoding.
    pub i16,
);

/// Supported messages in either direction. See the [module example](crate::cooperative).
///
/// Only the initial cooperative username borrows its original envelope.
#[derive(PartialEq)]
pub enum Packet<'a> {
    /// First primary slot recovery stage, ID 8.
    Connect {
        /// Borrowed requested account spelling, subject to authentication.
        username: &'a str,
        /// Requested X and Y in world tiles.
        position: [f32; 2],
    },
    /// Second primary slot recovery stage, ID 8.
    Ready {
        /// Client chunk grid width from 12 to 20.
        width: u8,
    },
    /// Server permission to proceed with local slot zero, ID 9.
    Granted,
    /// Safety report or server announcement, ID 23.
    Safety {
        /// Server-selected subject, or absent on an incoming local report.
        player: Option<OnlineId>,
        /// Current safety state.
        enabled: bool,
        /// Previous safety state.
        previous: bool,
        /// Remaining combat cooldown in real seconds.
        cooldown: f32,
        /// Remaining toggle time in real seconds.
        toggle: f32,
    },
    /// Request or acceptance sent from a local player, IDs 35 and 36.
    MedicalRequest {
        /// Requested operation.
        kind: Medical,
        /// Intended online recipient.
        target: OnlineId,
    },
    /// Server delivery of a resolved request or consent, IDs 35 and 36.
    MedicalDelivery {
        /// Operation delivered to the other player.
        kind: Medical,
        /// Resolved online sender.
        sender: OnlineId,
        /// Intended online recipient.
        target: OnlineId,
    },
    /// Server authority assignment, ID 45.
    Assigned(
        /// Ordered references, including repetitions and the empty list.
        Vec<ZombieId>,
    ),
    /// Client lookup request, ID 51.
    Missing(
        /// Nonempty list of unknown zombies.
        Vec<ZombieId>,
    ),
    /// Server updates a zombie's target, ID 55.
    Control {
        /// Zombie whose target changed.
        zombie: ZombieId,
        /// Character targeted by the zombie.
        player: OnlineId,
    },
    /// Client report of a fall, ID 57.
    Fall {
        /// Zombie whose fall is reported.
        zombie: ZombieId,
        /// Whether the zombie fell forwards.
        forward: bool,
    },
}

/// Validates `name` against the primary login spelling bounds.
///
/// # Errors
///
/// Rejects blank, excessive, control-containing and padded names.
fn username(name: &str) -> Result<(), Error> {
    check(
        (2..=32).contains(&name.encode_utf16().count())
            && name.trim() == name
            && !name.chars().any(char::is_control),
    )
}

/// Returns one validated signed zombie `id`.
///
/// # Errors
///
/// Rejects negative identities.
fn zombie(id: i16) -> Result<ZombieId, Error> {
    check(id >= 0)?;
    Ok(ZombieId(id))
}

/// Returns the list from `tail`, permitting a zero count only for `assignment`.
///
/// # Errors
///
/// Rejects negative, excessive or inconsistent counts and negative IDs.
fn zombies(mut tail: &[u8], assignment: bool) -> Result<Vec<ZombieId>, Error> {
    let count = usize::from(u16::from_be_bytes(
        take(&mut tail).map_err(|_| Error::Length)?,
    ));
    if count > MAX_ZOMBIES || (!assignment && count == 0) || tail.len() != count * 2 {
        return Err(Error::Length);
    }
    tail.as_chunks::<2>()
        .0
        .iter()
        .map(|bytes| zombie(i16::from_be_bytes(*bytes)))
        .collect()
}

/// Reads a canonical one-byte boolean from `value`.
///
/// # Errors
///
/// Rejects values other than zero and one.
fn flag(value: u8) -> Result<bool, Error> {
    check(value <= 1)?;
    Ok(value == 1)
}

/// Returns the slot and parsed stage from a cooperative `body` without granting access.
///
/// # Errors
///
/// Rejects a wrong envelope, out-of-range or inconsistent slots, invalid
/// names, coordinates, grid widths or unexpected lengths.
fn slot_request(body: &[u8]) -> Result<(u8, Packet<'_>), Error> {
    match body {
        [0x86, 0, 8, 1, slot @ 0..=3, rest @ ..] => {
            let mut r = Reader(rest);
            let name = r.text().map_err(|_| Error::Field)?;
            username(name)?;
            let position = [
                r.number(0., 65536.).map_err(|_| Error::Field)?,
                r.number(0., 65536.).map_err(|_| Error::Field)?,
            ];
            check(position.iter().all(|n| *n < 65536.))?;
            if !r.0.is_empty() {
                return Err(Error::Length);
            }
            Ok((
                *slot,
                Packet::Connect {
                    username: name,
                    position,
                },
            ))
        }
        [0x86, 0, 8, 2, slot @ 0..=3, repeated, width @ 12..=20] if slot == repeated => {
            Ok((*slot, Packet::Ready { width: *width }))
        }
        _ => Err(Error::Message),
    }
}

/// Encodes a private refusal for a valid cooperative request in `body`.
///
/// Use only after the living primary character entered a single-player
/// connection with all additional cooperative slots disabled. The reply
/// includes no client-provided name or coordinates.
///
/// # Errors
///
/// Rejects malformed or out-of-range requests before constructing a reply.
///
/// # Examples
///
/// ```
/// use protocol::cooperative::{Error,occupied_reply};
/// let denial=occupied_reply(&[0x86,0,8,2,1,1,13])?;
/// assert!(denial.starts_with(&[0x86,0,9,0,1]));
/// # Ok::<(),Error>(())
/// ```
pub fn occupied_reply(body: &[u8]) -> Result<Vec<u8>, Error> {
    let (slot, _) = slot_request(body)?;
    let reason = if slot == 0 {
        "Primary character already connected."
    } else {
        "Additional local players are disabled."
    };
    let mut reply = vec![0x86, 0, 9, 0, slot];
    reply.extend(
        i16::try_from(reason.len())
            .map_err(|_| Error::Length)?
            .to_be_bytes(),
    );
    reply.extend_from_slice(reason.as_bytes());
    Ok(reply)
}

/// Validates the complete message before returning an operation.
impl<'a> Packet<'a> {
    /// Decodes a complete game `body` from the client.
    ///
    /// Returns a message with an unresolved local slot. See the
    /// [module example](crate::cooperative).
    ///
    /// # Errors
    ///
    /// Rejects server-only forms, bad framing, non-primary slots, invalid
    /// names, world fields, flags, timers and entity references.
    pub fn decode_client(body: &'a [u8]) -> Result<Self, Error> {
        match body {
            [0x86, 0, 8, _, 0, ..] => slot_request(body).map(|(_, request)| request),
            [0x86, 0, 23, rest @ ..] => Self::safety(rest, false),
            [0x86, 0, 35 | 36, ..] => {
                let (kind, target) = Medical::decode(body)?;
                Ok(Self::MedicalRequest { kind, target })
            }
            [0x86, 0, 51, rest @ ..] => Ok(Self::Missing(zombies(rest, false)?)),
            &[0x86, 0, 57, a, b, front] => Ok(Self::Fall {
                zombie: zombie(i16::from_be_bytes([a, b]))?,
                forward: flag(front)?,
            }),
            _ => Err(Error::Message),
        }
    }

    /// Decodes a complete server `body` for the receiving client.
    ///
    /// The resulting player references are OnlineIDs. See the
    /// [module example](crate::cooperative).
    ///
    /// # Errors
    ///
    /// Rejects client-only forms, non-primary grants, invalid references,
    /// self-directed deliveries, invalid flags, timers and list sizes.
    pub fn decode_server(body: &'a [u8]) -> Result<Self, Error> {
        match body {
            [0x86, 0, 9, 1, 0] => Ok(Self::Granted),
            [0x86, 0, 23, rest @ ..] => Self::safety(rest, true),
            [0x86, 0, 35 | 36, ..] => {
                let (kind, id, target) = medical_fields(body)?;
                let sender = online(id)?;
                check(sender != target)?;
                Ok(Self::MedicalDelivery {
                    kind,
                    sender,
                    target,
                })
            }
            [0x86, 0, 45, rest @ ..] => Ok(Self::Assigned(zombies(rest, true)?)),
            &[0x86, 0, 55, a, b, c, d] => Ok(Self::Control {
                zombie: zombie(i16::from_be_bytes([a, b]))?,
                player: online(i16::from_be_bytes([c, d]))?,
            }),
            _ => Err(Error::Message),
        }
    }

    /// Checks the safety `tail` with online references only for `server` messages.
    ///
    /// # Errors
    ///
    /// Rejects malformed flags, identities, timers and incorrect sizes.
    fn safety(tail: &[u8], server: bool) -> Result<Self, Error> {
        let &[a, b, en, last, c, d, e, f, g, h, i, j] = tail else {
            return Err(Error::Length);
        };
        let id = i16::from_be_bytes([a, b]);
        let player = if server {
            Some(online(id)?)
        } else {
            check(id == 0)?;
            None
        };
        let cooldown = f32::from_be_bytes([c, d, e, f]);
        let toggle = f32::from_be_bytes([g, h, i, j]);
        check(cooldown.is_finite() && cooldown >= 0.0 && toggle.is_finite() && toggle >= 0.0)?;
        Ok(Self::Safety {
            player,
            enabled: flag(en)?,
            previous: flag(last)?,
            cooldown,
            toggle,
        })
    }

    /// Serializes the validated operation as one complete game envelope.
    ///
    /// The variant determines the direction. See the [module example](crate::cooperative).
    ///
    /// # Errors
    ///
    /// Rejects invalid names, coordinates, grid widths, actors, timers,
    /// self-directed medical deliveries and unsupported list sizes.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut out = vec![0x86, 0];
        match self {
            Self::Connect {
                username: name,
                position,
            } => {
                username(name)?;
                check(position.iter().all(|n| (0.0..65536.0).contains(n)))?;
                out.extend([8, 1, 0]);
                out.extend(
                    i16::try_from(name.len())
                        .map_err(|_| Error::Length)?
                        .to_be_bytes(),
                );
                out.extend_from_slice(name.as_bytes());
                out.extend_from_slice(position.map(f32::to_be_bytes).as_flattened());
            }
            Self::Ready { width } => {
                check((12..=20).contains(width))?;
                out.extend([8, 2, 0, 0, *width]);
            }
            Self::Granted => out.extend([9, 1, 0]),
            Self::Safety {
                player,
                enabled,
                previous,
                cooldown,
                toggle,
            } => {
                check(
                    cooldown.is_finite()
                        && *cooldown >= 0.0
                        && toggle.is_finite()
                        && *toggle >= 0.0,
                )?;
                out.push(23);
                out.extend(online(player.map_or(0, |id| id.0))?.0.to_be_bytes());
                out.extend([u8::from(*enabled), u8::from(*previous)]);
                out.extend(cooldown.to_be_bytes());
                out.extend(toggle.to_be_bytes());
            }
            Self::MedicalRequest { kind, target } => {
                out.extend([kind.code(), 0, 0]);
                out.extend(online(target.0)?.0.to_be_bytes());
            }
            Self::MedicalDelivery {
                kind,
                sender,
                target,
            } => return Ok(kind.encode(*sender, *target)?.to_vec()),
            Self::Assigned(ids) | Self::Missing(ids) => {
                let assignment = matches!(self, Self::Assigned(_));
                if ids.len() > MAX_ZOMBIES || (!assignment && ids.is_empty()) {
                    return Err(Error::Length);
                }
                out.push(if assignment { 45 } else { 51 });
                out.extend(
                    i16::try_from(ids.len())
                        .map_err(|_| Error::Length)?
                        .to_be_bytes(),
                );
                for id in ids {
                    out.extend(zombie(id.0)?.0.to_be_bytes());
                }
            }
            Self::Control { zombie: id, player } => {
                out.push(55);
                out.extend(zombie(id.0)?.0.to_be_bytes());
                out.extend(online(player.0)?.0.to_be_bytes());
            }
            Self::Fall {
                zombie: id,
                forward,
            } => {
                out.push(57);
                out.extend(zombie(id.0)?.0.to_be_bytes());
                out.push(u8::from(*forward));
            }
        }
        Ok(out)
    }
}
