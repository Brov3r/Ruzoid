//! Local and observer ConnectedPlayer replies for no-Steam survivors.
//!
//! The transport sends the returned body reliably and in order on channel zero.
//! The server owns the account, saved position, item identity and clock.
//!
//! # Examples
//!
//! ```
//! use protocol::connected::{BareHandsId, ConnectedPlayer, GameTime, OnlineId};
//! let reply = ConnectedPlayer {
//!     online_id: OnlineId(4),
//!     bare_hands: BareHandsId(100),
//!     position: [1200.5, 3400.5, 0.0],
//!     username: "Tester",
//!     time: GameTime {
//!         nights_survived: 0, previous_hour: 0.0, hour: 9.0,
//!         day: 8, month: 6, year: 1993, frequency: 90000, last_wipe: 1_800_000_000,
//!     },
//!     hours_survived: 0.0,
//! };
//! let body = reply.encode()?;
//! assert_eq!(&body[..8], &[0x86, 0, 7, 0xff, 0xff, 0, 0, 4]);
//! # Ok::<(), protocol::login::Error>(())
//! ```
//!
//! See [`RemotePlayer`] for the introduction sent to another connection.
pub(super) mod appearance;

use crate::{
    login::Error,
    world::{InitialState, Writer, game_time, user_role},
};

/// Session-scoped player identity used by the game. See the [module example](crate::connected).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct OnlineId(
    /// Validated on encoding against the client's inclusive range of 0 through 1023.
    pub i16,
);

/// Server-assigned identity of the player's bare-hands item. See [ConnectedPlayer].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BareHandsId(
    /// Opaque signed item identifier, separate from the item dictionary index.
    pub i32,
);

/// Server-owned PvP protection shared by both introductions and ID 23.
///
/// # Examples
///
/// ```
/// use protocol::connected::{OnlineId, Safety};
/// let off = Safety { enabled: false, toggle: 2.0, ..Safety::default() };
/// assert_eq!(off.notification(OnlineId(4))?.len(), 15);
/// # Ok::<(), protocol::login::Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Safety {
    /// Current protection, including during a pending transition.
    pub enabled: bool,
    /// Protection immediately before the most recent toggle.
    pub previous: bool,
    /// Remaining combat cooldown in real seconds.
    pub cooldown: f32,
    /// Remaining toggle delay in real seconds.
    pub toggle: f32,
}

/// Fresh survivors begin protected with no pending timers.
impl Default for Safety {
    /// Returns the initial state captured in the local and observer replies.
    fn default() -> Self {
        Self {
            enabled: true,
            previous: true,
            cooldown: 0.0,
            toggle: 0.0,
        }
    }
}

/// Uses the same two flags and two timer fields in IDs 7 and 23.
impl Safety {
    /// Encodes the reliable unordered ID 23 notification for `player`. See [Safety].
    ///
    /// # Errors
    ///
    /// Rejects invalid player IDs or negative or nonfinite timers.
    pub fn notification(self, player: OnlineId) -> Result<Vec<u8>, Error> {
        crate::cooperative::Packet::Safety {
            player: Some(player),
            enabled: self.enabled,
            previous: self.previous,
            cooldown: self.cooldown,
            toggle: self.toggle,
        }
        .encode()
        .map_err(|_| Error::Field)
    }
}

/// World clock snapshot for the local reply. See the [module example](crate::connected).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GameTime {
    /// Nonnegative number of nights elapsed in the world.
    pub nights_survived: i32,
    /// Previous time of day in fractional hours, from 0 inclusive to 24 exclusive.
    pub previous_hour: f32,
    /// Current time of day in fractional hours, from 0 inclusive to 24 exclusive.
    pub hour: f32,
    /// Zero-based day within the selected month.
    pub day: i32,
    /// Zero-based month, January through December.
    pub month: i32,
    /// Positive calendar year, such as 1993.
    pub year: i32,
    /// Emergency broadcast frequency in kHz, matching the world setup.
    pub frequency: u32,
    /// Time of the last world reset in Unix seconds.
    pub last_wipe: u32,
}

/// Calendar checks and initial values shared with world setup.
impl GameTime {
    /// Returns the initial Apocalypse clock with the radio and reset data from `state`.
    pub(crate) fn initial(state: &InitialState) -> Self {
        Self {
            nights_survived: 0,
            previous_hour: 0.0,
            hour: 9.0,
            day: 8,
            month: 6,
            year: 1993,
            frequency: state.frequency,
            last_wipe: state.last_wipe,
        }
    }

    /// Returns whether both hour samples and the zero-based calendar date are valid.
    fn valid(&self) -> bool {
        let leap = self.year % 4 == 0 && (self.year % 100 != 0 || self.year % 400 == 0);
        let days = match self.month {
            1 => 28 + i32::from(leap),
            3 | 5 | 8 | 10 => 30,
            0 | 2 | 4 | 6 | 7 | 9 | 11 => 31,
            _ => return false,
        };
        self.year > 0
            && (0..days).contains(&self.day)
            && self.nights_survived >= 0
            && (0.0..24.0).contains(&self.previous_hour)
            && (0.0..24.0).contains(&self.hour)
    }
}

/// Own-player admission for a survivor with the ordinary user role and no attachments.
///
/// The authenticated username is borrowed for `'a`. The client already has the
/// character's appearance and inventory. See the [module example](crate::connected).
pub struct ConnectedPlayer<'a> {
    /// Live player identity assigned by the server.
    pub online_id: OnlineId,
    /// Server-owned identity of the unarmed item.
    pub bare_hands: BareHandsId,
    /// Saved X, Y and Z in world tiles.
    pub position: [f32; 3],
    /// Canonical account name, also used as the display name for an ordinary player.
    pub username: &'a str,
    /// Current world clock and emergency station information.
    pub time: GameTime,
    /// Finite, nonnegative in-game hours lived by this survivor.
    pub hours_survived: f64,
}

/// Owned public character fields for introducing a survivor to other players.
///
/// Build this once with [`Self::from_character`] and share it with each
/// observer. It contains character names and appearance, so keep it out of
/// logs. See the [`RemotePlayer`] example.
pub struct Appearance {
    /// Validated descriptor, human visual and counted list of worn visuals.
    visuals: Vec<u8>,
    /// Verified traits, XP, levels and multiplier table.
    experience: Vec<u8>,
}

/// Introduction of a different connected survivor to the recipient.
///
/// Borrows the authenticated name and validated [`Appearance`] for `'a`.
/// The live position can differ from the last durable checkpoint.
///
/// # Examples
///
/// Introduce a character with no starting equipment to an observer.
///
/// ```
/// use protocol::{
///     character::{Benefits, Definitions, initial},
///     connected::{Appearance, BareHandsId, OnlineId, RemotePlayer},
///     create::CreatePlayer,
///     login::Error,
/// };
/// let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/create-player.bin"));
/// let mut request = CreatePlayer::decode(bytes)?;
/// request.worn.clear();
/// let mut rules = Definitions::default();
/// rules.professions.insert(request.profession.to_owned(), Benefits::default());
/// let save = initial(&request, [1200.5, 3400.5, 0.0], &rules)?;
/// let appearance = Appearance::from_character(&save, &rules)?;
/// let player = RemotePlayer {
///     online_id: OnlineId(4),
///     bare_hands: BareHandsId(101),
///     position: [1201.5, 3400.25, 0.0],
///     username: "Second",
///     hours_survived: 0.125,
///     appearance: &appearance,
/// };
/// let body = player.encode()?;
/// assert_eq!(&body[..5], &[0x86, 0, 7, 0, 4]);
/// let changed = player.encode_with_preferences(Default::default(), [0.0, 0.5, 1.0], [false, true])?;
/// assert_eq!(body.len(), changed.len());
/// assert_ne!(body, changed);
/// # Ok::<(), Error>(())
/// ```
pub struct RemotePlayer<'a> {
    /// Active server-assigned identity of the observed survivor.
    pub online_id: OnlineId,
    /// Server-assigned identity of the survivor's bare hands.
    pub bare_hands: BareHandsId,
    /// Current server-accepted X, Y and Z in world tiles.
    pub position: [f32; 3],
    /// Canonical account name, also used as the display name.
    pub username: &'a str,
    /// Finite, nonnegative in-game hours lived by the survivor.
    pub hours_survived: f64,
    /// Character fields validated against the current world's definitions.
    pub appearance: &'a Appearance,
}

/// Encodes an observer introduction without the local clock or player slot.
impl RemotePlayer<'_> {
    /// Returns an owned game envelope for reliable ordered channel zero.
    ///
    /// See the [`RemotePlayer`] example.
    ///
    /// # Errors
    ///
    /// Rejects invalid online IDs, malformed or oversized account names,
    /// invalid world coordinates or invalid survival hours.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.encode_with_safety(Safety::default())
    }

    /// Introduces the player with the server's current `safety`. See [RemotePlayer].
    ///
    /// # Errors
    ///
    /// Returns the errors of [Self::encode] and rejects invalid timers.
    pub fn encode_with_safety(&self, safety: Safety) -> Result<Vec<u8>, Error> {
        self.encode_with_preferences(safety, [1.0; 3], [true, false])
    }

    /// Introduces the survivor with the current `safety` and public preferences.
    ///
    /// The `speech` components are normalized red, green and blue. The `faction`
    /// pair specifies tag display followed by faction PvP. See [RemotePlayer].
    ///
    /// # Errors
    ///
    /// Returns the errors of [Self::encode_with_safety] and rejects a nonfinite
    /// or out-of-range speech component.
    pub fn encode_with_preferences(
        &self,
        safety: Safety,
        speech: [f32; 3],
        faction: [bool; 2],
    ) -> Result<Vec<u8>, Error> {
        if !speech.iter().all(|v| (0.0..=1.0).contains(v)) {
            return Err(Error::Field);
        }
        validate(
            self.online_id,
            self.position,
            self.username,
            self.hours_survived,
        )?;
        let capacity = 152
            + 2 * self.username.len()
            + self.appearance.visuals.len()
            + self.appearance.experience.len();
        let mut w = Writer(Vec::with_capacity(capacity));
        w.0.extend([0x86, 0, 7]);
        w.0.extend(self.online_id.0.to_be_bytes());
        write_survivor(
            &mut w,
            self.bare_hands,
            self.position,
            self.username,
            self.hours_survived,
            Some(self.appearance),
            Preferences {
                safety,
                speech,
                faction,
            },
        )?;
        Ok(w.0)
    }
}

/// Constructs only the recipient's own primary-player variant.
impl ConnectedPlayer<'_> {
    /// Returns an owned game envelope for the authenticated recipient.
    ///
    /// The local player marker precedes slot zero and the assigned online ID.
    /// See the [module example](crate::connected).
    ///
    /// # Errors
    ///
    /// Rejects an out-of-range online ID, a name outside 2–32 UTF-16 units,
    /// control characters, invalid world coordinates, clock or survival hours,
    /// and unrepresentable wire lengths. No partial envelope is returned.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        self.encode_with_safety(Safety::default())
    }

    /// Introduces the owner with the restored `safety`. See [ConnectedPlayer].
    ///
    /// # Errors
    ///
    /// Returns the errors of [Self::encode] and rejects invalid timers.
    pub fn encode_with_safety(&self, safety: Safety) -> Result<Vec<u8>, Error> {
        validate(
            self.online_id,
            self.position,
            self.username,
            self.hours_survived,
        )?;
        if !self.time.valid() {
            return Err(Error::Field);
        }
        // The fixed fields occupy 409 bytes alongside two copies of the name.
        let mut w = Writer(Vec::with_capacity(409 + 2 * self.username.len()));
        w.0.extend([0x86, 0, 7, 0xff, 0xff, 0]);
        w.0.extend(self.online_id.0.to_be_bytes());
        game_time(&mut w, &self.time)?;
        write_survivor(
            &mut w,
            self.bare_hands,
            self.position,
            self.username,
            self.hours_survived,
            None,
            Preferences {
                safety,
                speech: [1.0; 3],
                faction: [true, false],
            },
        )?;
        Ok(w.0)
    }
}

/// Checks the active `online_id`, current `position`, `username` and `hours_survived`.
///
/// # Errors
///
/// Rejects invalid IDs, account names outside 2–32 UTF-16 units or containing
/// control characters, out-of-world positions and negative or nonfinite hours.
fn validate(
    online_id: OnlineId,
    position: [f32; 3],
    username: &str,
    hours_survived: f64,
) -> Result<(), Error> {
    if !(0..1024).contains(&online_id.0) {
        return Err(Error::Index);
    }
    let [x, y, z] = position;
    if username.len() > 128
        || !(2..=32).contains(&username.encode_utf16().count())
        || username.chars().any(char::is_control)
        || !(0.0..65536.0).contains(&x)
        || !(0.0..65536.0).contains(&y)
        || !(-32.0..=31.0).contains(&z)
        || !hours_survived.is_finite()
        || hours_survived < 0.0
    {
        return Err(Error::Field);
    }
    Ok(())
}

/// Verified session fields shared by both introduction variants.
struct Preferences {
    /// Current protection state with remaining timers.
    safety: Safety,
    /// Normalized speech RGB, independent of the tag color.
    speech: [f32; 3],
    /// Display the tag and permit faction PvP, respectively.
    faction: [bool; 2],
}

/// Adds identity, role and survivor fields to `w` after the variant-specific header.
///
/// Writes the server's `bare_hands`, `position`, `username` and `hours_survived`.
/// Both variants carry `preferences`. Only observers receive the two extra blocks from `appearance`.
///
/// # Errors
///
/// Discard the partial envelope on invalid string lengths or safety timers.
fn write_survivor(
    w: &mut Writer,
    bare_hands: BareHandsId,
    position: [f32; 3],
    username: &str,
    hours_survived: f64,
    appearance: Option<&Appearance>,
    preferences: Preferences,
) -> Result<(), Error> {
    let Preferences {
        safety,
        speech,
        faction,
    } = preferences;
    w.int(bare_hands.0);
    for coordinate in position {
        w.0.extend(coordinate.to_be_bytes());
    }
    w.utf(username)?;
    if let Some(fields) = appearance {
        w.0.extend_from_slice(&fields.visuals);
    }
    if !safety.cooldown.is_finite()
        || safety.cooldown < 0.0
        || !safety.toggle.is_finite()
        || safety.toggle < 0.0
    {
        return Err(Error::Field);
    }
    w.0.extend([u8::from(safety.enabled), u8::from(safety.previous)]);
    w.0.extend(safety.cooldown.to_be_bytes());
    w.0.extend(safety.toggle.to_be_bytes());
    w.int(0); // No cheats.
    user_role(w)?;
    w.int(0); // No extra flags.
    if let Some(fields) = appearance {
        w.0.extend_from_slice(&fields.experience);
    }
    w.utf("")?;
    let white = [1.0f32.to_be_bytes(); 3];
    w.0.extend_from_slice(white.as_flattened());
    w.0.extend(hours_survived.to_be_bytes());
    w.int(0); // No kills in the initial character store.
    w.utf(username)?;
    w.0.extend_from_slice(speech.map(f32::to_be_bytes).as_flattened());
    w.0.extend(faction.map(u8::from));
    w.0.push(1); // Auto-drink on.
    w.int(0); // No attachments.
    // Both captured variants have zero remote levels, independently of XP.
    w.0.extend([0; 12]);
    Ok(())
}
