//! Direct no-Steam player queries, server time and player-attached audio.
//!
//! Decode only complete envelopes. The caller must establish membership and
//! check the authenticated player before sharing any sound or roster.
//!
//! # Examples
//!
//! ```
//! use protocol::{connected::OnlineId, services::{Clock, Player, Query, roster, players, user_role, Sound}};
//! assert_eq!(Query::decode(&[0x86, 0, 187])?, Query::Players);
//! let list = roster(&[Player { account: "Alex", display: "Alex", ping: 8 }])?;
//! assert_eq!(players(&list)?[0].ping, 8);
//! let time = Clock { hour: 9.0, nights: 0 };
//! assert_eq!(Clock::decode(&time.encode()?)?, time);
//! assert_eq!(user_role(OnlineId(4))?[..3], [0x86, 1, 48]);
//! let sound = Sound::decode(b"\x86\x00\xb1\x02\x00\x04\x00\x06Eating\x00")?;
//! assert_eq!(sound.encode(OnlineId(4))?[2], 177);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::{
    connected::OnlineId,
    create::Reader,
    login::{Error, take},
    world::{self, Writer},
};

/// Header-only client requests. See [the examples](crate::services).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Query {
    /// Ask for the current connected player list.
    Players,
    /// Notify the server's mod data hook.
    ModData,
}

/// Recognizes requests independently of the response sharing ID 187.
impl Query {
    /// Identifies a complete client `body`. See [the examples](crate::services).
    ///
    /// # Errors
    ///
    /// Rejects different IDs, truncated requests and any payload.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        match body {
            [0x86, 0, 187] => Ok(Self::Players),
            [0x86, 0, 208] => Ok(Self::ModData),
            _ => Err(Error::Message),
        }
    }
}

/// A visible player in a no-Steam roster. See [roster].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Player<'a> {
    /// Authenticated spelling borrowed for the response lifetime.
    pub account: &'a str,
    /// Public display name.
    pub display: &'a str,
    /// Round trip time in milliseconds.
    pub ping: i16,
}

/// Bounds the entry's names and ping for symmetric encoding.
impl Player<'_> {
    /// Checks both UTF fields against the shared reader's limits.
    fn valid(self) -> bool {
        self.ping >= 0
            && [self.account, self.display]
                .into_iter()
                .all(|s| !s.trim().is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
    }
}

/// Encodes the visible `entries` in the supplied order. See [the example](crate::services).
///
/// # Errors
///
/// Rejects over 128 entries, empty or invalid names and negative pings.
pub fn roster(entries: &[Player<'_>]) -> Result<Vec<u8>, Error> {
    if entries.len() > 128 {
        return Err(Error::Length);
    }
    let mut w = Writer(vec![0x86, 0, 187]);
    w.int(i32::try_from(entries.len()).map_err(|_| Error::Length)?);
    for entry in entries {
        if !entry.valid() {
            return Err(Error::Field);
        }
        w.utf(entry.account)?;
        w.utf(entry.display)?;
        w.0.extend(entry.ping.to_be_bytes());
    }
    Ok(w.0)
}

/// Borrows names from a complete roster `body`. See [the example](crate::services).
///
/// # Errors
///
/// Rejects unsupported counts, invalid names, negative pings and bad framing.
pub fn players(body: &[u8]) -> Result<Vec<Player<'_>>, Error> {
    let mut r = Reader(body.strip_prefix(&[0x86, 0, 187]).ok_or(Error::Message)?);
    let count = usize::try_from(r.int()?).map_err(|_| Error::Length)?;
    if count > 128 || count > r.0.len() / 8 {
        return Err(Error::Length);
    }
    let mut result = Vec::with_capacity(count);
    for _ in 0..count {
        let entry = Player {
            account: r.text()?,
            display: r.text()?,
            ping: i16::from_be_bytes(take(&mut r.0)?),
        };
        if !entry.valid() {
            return Err(Error::Field);
        }
        result.push(entry);
    }
    if !r.0.is_empty() {
        return Err(Error::Length);
    }
    Ok(result)
}

/// Regular-speed time announcement. See [the example](crate::services).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Clock {
    /// Fractional local game hour in the half-open interval 0 to 24.
    pub hour: f32,
    /// Completed nights in the server calendar.
    pub nights: i32,
}

/// Checks the regular-speed form independently from transport clock samples.
impl Clock {
    /// Checks calendar bounds, including non-finite hours.
    ///
    /// # Errors
    ///
    /// Rejects invalid values before encoding or exposing them.
    fn checked(self) -> Result<Self, Error> {
        if self.nights < 0 || !(0.0..24.0).contains(&self.hour) {
            return Err(Error::Field);
        }
        Ok(self)
    }
    /// Reads the server's complete time `body`. See [the example](crate::services).
    ///
    /// # Errors
    ///
    /// Rejects malformed framing, fast-forward and invalid calendar fields.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut r = body
            .strip_prefix(&[0x86, 0, 106, 0])
            .ok_or(Error::Message)?;
        let time = Self {
            hour: f32::from_be_bytes(take(&mut r)?),
            nights: i32::from_be_bytes(take(&mut r)?),
        };
        if !r.is_empty() {
            return Err(Error::Length);
        }
        time.checked()
    }
    /// Builds the periodic reliable announcement. See [the example](crate::services).
    ///
    /// # Errors
    ///
    /// Rejects invalid hours and negative night counts.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        self.checked()?;
        let mut body = vec![0x86, 0, 106, 0];
        body.extend(self.hour.to_be_bytes());
        body.extend(self.nights.to_be_bytes());
        Ok(body)
    }
}

/// Publishes the ordinary user role for `player`. See [the example](crate::services).
///
/// # Errors
///
/// Rejects a negative identity or an unrepresentable role description.
pub fn user_role(player: OnlineId) -> Result<Vec<u8>, Error> {
    if player.0 < 0 {
        return Err(Error::Index);
    }
    let mut w = Writer(vec![0x86, 1, 48]);
    w.0.extend(player.0.to_be_bytes());
    world::user_role(&mut w)?;
    Ok(w.0)
}

/// A checked vocal cue for a player's shout. See [the module](crate::services).
///
/// # Examples
///
/// ```
/// use protocol::{connected::OnlineId,services::Voice};
/// let bytes=Voice::Hey.encode(OnlineId(4))?;
/// assert_eq!(Voice::decode(&bytes)?,(OnlineId(4),Voice::Hey));
/// # Ok::<(),protocol::login::Error>(())
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Voice {
    /// Short attention call observed with the shout gesture.
    Hey,
    /// Alternate attention call in the same gesture.
    Psst,
}

/// Handles voice playback separately from sounds with a material extension.
impl Voice {
    /// Returns the claimed online ID and vocal cue from `body`. See [Voice].
    ///
    /// # Errors
    ///
    /// Rejects invalid identities, cue names, flags and trailing data.
    pub fn decode(body: &[u8]) -> Result<(OnlineId, Self), Error> {
        let mut r = Reader(
            body.strip_prefix(&[0x86, 0, 177, 2])
                .ok_or(Error::Message)?,
        );
        let id = OnlineId(i16::from_be_bytes(take(&mut r.0)?));
        let name = r.text()?;
        if !(0..1024).contains(&id.0) || r.0 != [2] {
            return Err(Error::Field);
        }
        let value = match name {
            "WhisperHey" => Self::Hey,
            "WhisperPsst" => Self::Psst,
            _ => return Err(Error::Field),
        };
        Ok((id, value))
    }

    /// Builds the observed vocal form using the authoritative `player`. See [Voice].
    ///
    /// # Errors
    ///
    /// Rejects IDs outside the supported player range or unencodable strings.
    pub fn encode(self, player: OnlineId) -> Result<Vec<u8>, Error> {
        if !(0..1024).contains(&player.0) {
            return Err(Error::Index);
        }
        let mut w = Writer(vec![0x86, 0, 177, 2]);
        w.0.extend(player.0.to_be_bytes());
        w.utf(match self {
            Self::Hey => "WhisperHey",
            Self::Psst => "WhisperPsst",
        })?;
        w.0.push(2);
        Ok(w.0)
    }
}

/// A validated player sound borrowing its cue from the original envelope.
/// See [the example](crate::services).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sound<'a> {
    /// Claimed online identity, checked by the session owner.
    pub player: OnlineId,
    /// Short ASCII cue name, never a path.
    pub cue: &'a str,
    /// Stop trigger, absent for playback.
    pub stop: Option<bool>,
    /// Playback with the observed material byte 1.
    pub material: bool,
}

/// Wraps player-attached play and stop events only.
impl<'a> Sound<'a> {
    /// Checks a cue and excludes mixed play and stop fields.
    fn valid(self) -> bool {
        !(self.stop.is_some() && self.material)
            && (1..=64).contains(&self.cue.len())
            && self
                .cue
                .bytes()
                .all(|v| v.is_ascii_alphanumeric() || v == b'_')
    }
    /// Validates one complete `body` without resolving assets. See [the example](crate::services).
    ///
    /// # Errors
    ///
    /// Rejects malformed lengths, object types other than players, invalid IDs,
    /// unsafe cue names and unknown flags or suffixes.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let (stop, rest) = match body {
            [0x86, 0, 177, 2, rest @ ..] => (None, rest),
            [0x86, 0, 184, t @ 0..=1, 2, rest @ ..] => (Some(*t == 1), rest),
            _ => return Err(Error::Message),
        };
        let mut r = Reader(rest);
        let player = OnlineId(i16::from_be_bytes(take(&mut r.0)?));
        let cue = r.text()?;
        let material = match (stop, r.0) {
            (Some(_), []) | (None, [0]) => false,
            (None, [8, 1]) => true,
            _ => return Err(Error::Length),
        };
        let sound = Self {
            player,
            cue,
            stop,
            material,
        };
        if player.0 < 0 || !sound.valid() {
            return Err(Error::Field);
        }
        Ok(sound)
    }
    /// Rebuilds the sound for the authenticated `player`. See [the example](crate::services).
    ///
    /// # Errors
    ///
    /// Rejects invalid cue names, mixed play and stop fields or negative IDs.
    pub fn encode(self, player: OnlineId) -> Result<Vec<u8>, Error> {
        if player.0 < 0 || !self.valid() {
            return Err(Error::Field);
        }
        let mut w = Writer(match self.stop {
            Some(trigger) => vec![0x86, 0, 184, u8::from(trigger), 2],
            None => vec![0x86, 0, 177, 2],
        });
        w.0.extend(player.0.to_be_bytes());
        w.utf(self.cue)?;
        if self.stop.is_none() {
            if self.material {
                w.0.extend([8, 1]);
            } else {
                w.0.push(0);
            }
        }
        Ok(w.0)
    }
}
