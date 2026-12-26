//! Client submission of a new primary character on Build 42.23.0.
//!
//! The request has no authenticated account identifier or world position.
//! Callers must check the current session, applicable content and spawn lists.
//!
//! # Examples
//!
//! ```
//! use protocol::create::CreatePlayer;
//! let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/create-player.bin"));
//! let player = CreatePlayer::decode(body)?;
//! assert_eq!(player.profession, "base:unemployed");
//! assert_eq!(player.worn.len(), 5);
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::login::{Error, PlayerSlot, take};

/// One starting clothing selection. Strings borrow the [CreatePlayer] body.
///
/// See the [module example](crate::create).
pub struct WornItem<'a> {
    /// Vanilla body location including its namespace.
    pub location: &'a str,
    /// Unqualified item type, to be resolved against the world's item registry.
    pub kind: &'a str,
    /// Client texture identifier, never a local filesystem path.
    pub texture: &'a str,
    /// Item color in normalized red, green, blue and alpha order.
    pub color: [f32; 4],
    /// Base texture index or −1 for the unspecified variant.
    pub base_texture: i32,
    /// Alternate texture index or −1 for the unspecified variant.
    pub texture_choice: i32,
    /// Visual tint in normalized red, green, blue and alpha order.
    pub tint: [f32; 4],
}

/// Structurally checked character attributes borrowing one complete game body.
///
/// The raw descriptor and visual contain private fields. Avoid logging them
/// or deriving account identity from the names. The snapshot encoder can
/// replace the boost table independently of the appearance and voice.
///
/// See the [module example](crate::create).
pub struct CreatePlayer<'a> {
    /// Primary local player slot, independent of the connection slot.
    pub slot: PlayerSlot,
    /// Name of the selected spawn region.
    pub region: &'a str,
    /// Vanilla resource location including the `base:` namespace.
    pub profession: &'a str,
    /// Given name chosen in the editor.
    pub forename: &'a str,
    /// Family name chosen in the editor.
    pub surname: &'a str,
    /// Whether the descriptor selects the female model.
    pub female: bool,
    /// Voice variant in the range 0 through 3.
    pub voice_type: u8,
    /// Complete serialized SurvivorDesc, including the submitted boost map.
    pub descriptor: &'a [u8],
    /// Descriptor fields preceding the boost count.
    pub(crate) before_boosts: &'a [u8],
    /// Voice fields following the last boost.
    pub(crate) after_boosts: &'a [u8],
    /// Serialized HumanVisual including its nested appearance records.
    pub visual: &'a [u8],
    /// Requested skill boosts by perk ID. Game rules determine valid levels.
    pub boosts: Vec<(&'a str, i32)>,
    /// Selected starting clothing in the order sent by the client.
    pub worn: Vec<WornItem<'a>>,
    /// Distinct vanilla trait resource locations in client order.
    pub traits: Vec<&'a str>,
}

/// Checked reader for shared fields of an editor submission and a saved survivor.
pub(super) struct Reader<'a>(
    /// Unconsumed suffix of the game message.
    pub(super) &'a [u8],
);

/// Field readers consume only the data of the current submission.
impl<'a> Reader<'a> {
    /// Returns and consumes the next `n` bytes.
    ///
    /// # Errors
    ///
    /// Rejects a truncated field before moving the cursor.
    pub(super) fn bytes(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (part, rest) = self.0.split_at_checked(n).ok_or(Error::Length)?;
        self.0 = rest;
        Ok(part)
    }

    /// Returns the next byte.
    ///
    /// # Errors
    ///
    /// Fails if the submission has ended.
    fn byte(&mut self) -> Result<u8, Error> {
        Ok(u8::from_be_bytes(take(&mut self.0)?))
    }

    /// Returns the next signed 32-bit field in game byte order.
    ///
    /// # Errors
    ///
    /// Fails if fewer than four bytes remain.
    pub(super) fn int(&mut self) -> Result<i32, Error> {
        Ok(i32::from_be_bytes(take(&mut self.0)?))
    }

    /// Returns a nonnegative short count bounded by `limit` and remaining bytes.
    ///
    /// # Errors
    ///
    /// Rejects missing, negative and excessive counts.
    pub(super) fn count(&mut self, limit: usize) -> Result<usize, Error> {
        let n = usize::from(u16::from_be_bytes(take(&mut self.0)?));
        if n > limit || n > self.0.len() {
            return Err(Error::Length);
        }
        Ok(n)
    }

    /// Returns a borrowed UTF value, allowing empty model fields.
    ///
    /// # Errors
    ///
    /// Rejects invalid lengths, malformed UTF-8 and control characters.
    pub(super) fn text(&mut self) -> Result<&'a str, Error> {
        let size = self.count(256)?;
        let value = str::from_utf8(self.bytes(size)?).map_err(|_| Error::Field)?;
        if value.chars().any(char::is_control) {
            return Err(Error::Field);
        }
        Ok(value)
    }

    /// Returns a required nonblank text value.
    ///
    /// # Errors
    ///
    /// Rejects invalid or blank text.
    fn name(&mut self) -> Result<&'a str, Error> {
        let value = self.text()?;
        if value.trim().is_empty() {
            return Err(Error::Field);
        }
        Ok(value)
    }

    /// Reads a canonical vanilla resource location.
    ///
    /// # Errors
    ///
    /// Rejects missing, unqualified, malformed or non-vanilla identifiers.
    pub(super) fn resource(&mut self) -> Result<&'a str, Error> {
        let value = self.name()?;
        let path = value.strip_prefix("base:").ok_or(Error::Field)?;
        // A few vanilla trait IDs, including "out of shape", contain spaces.
        if path.is_empty()
            || path.trim() != path
            || !path
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b' '))
        {
            return Err(Error::Field);
        }
        Ok(value)
    }

    /// Returns one finite f32 within the inclusive interval `low` to `high`.
    ///
    /// # Errors
    ///
    /// Rejects truncated, non-finite or out-of-range values.
    pub(super) fn number(&mut self, low: f32, high: f32) -> Result<f32, Error> {
        let value = f32::from_be_bytes(take(&mut self.0)?);
        if !(low..=high).contains(&value) {
            return Err(Error::Field);
        }
        Ok(value)
    }

    /// Reads four normalized color channels.
    ///
    /// # Errors
    ///
    /// Rejects a missing or invalid component.
    fn color(&mut self) -> Result<[f32; 4], Error> {
        let mut color = [0.0; 4];
        for component in &mut color {
            *component = self.number(0.0, 1.0)?;
        }
        Ok(color)
    }

    /// Reads one body location and the corresponding item and tint fields.
    ///
    /// # Errors
    ///
    /// Rejects malformed names, texture indices or normalized colors.
    fn worn_item(&mut self) -> Result<WornItem<'a>, Error> {
        let item = WornItem {
            location: self.resource()?,
            kind: self.name()?,
            texture: self.name()?,
            color: self.color()?,
            base_texture: self.int()?,
            texture_choice: self.int()?,
            tint: self.color()?,
        };
        if !(-1..=127).contains(&item.base_texture) || !(-1..=127).contains(&item.texture_choice) {
            return Err(Error::Field);
        }
        Ok(item)
    }

    /// Consumes `arrays` independent per-body-part byte sequences.
    ///
    /// # Errors
    ///
    /// Rejects a truncated list or a length above the eighteen body parts.
    fn body_arrays(&mut self, arrays: usize) -> Result<(), Error> {
        for _ in 0..arrays {
            let size = self.byte()?;
            if size > 18 {
                return Err(Error::Length);
            }
            self.bytes(usize::from(size))?;
        }
        Ok(())
    }

    /// Checks one ItemVisual embedded in a body appearance or held item.
    ///
    /// # Errors
    ///
    /// Rejects invalid flags, malformed fields or excessive arrays.
    pub(super) fn body_item(&mut self) -> Result<(), Error> {
        let flags = self.byte()?;
        if flags & !0x1f != 0 {
            return Err(Error::Field);
        }
        self.text()?;
        self.text()?;
        self.text()?;
        for (bit, size) in [(1, 3), (2, 1), (4, 1)] {
            if flags & bit != 0 {
                self.bytes(size)?;
            }
        }
        if flags & 8 != 0 {
            self.number(f32::MIN, f32::MAX)?;
        }
        if flags & 16 != 0 {
            self.name()?;
        }
        self.body_arrays(6)
    }

    /// Reads the variable-length appearance and returns its exact encoded span.
    ///
    /// # Errors
    ///
    /// Rejects unknown flags, missing payloads and excessive nested counts.
    pub(super) fn appearance(&mut self) -> Result<&'a [u8], Error> {
        let start = self.0;
        let flags = self.byte()?;
        if flags & !0x7e != 0 {
            return Err(Error::Field);
        }
        for bit in [4, 2, 8] {
            if flags & bit != 0 {
                self.bytes(3)?;
            }
        }
        self.bytes(3)?;
        for bit in [64, 16, 32] {
            if flags & bit != 0 {
                self.text()?;
            }
        }
        self.body_arrays(3)?;
        let count = self.byte()?;
        if count > 16 {
            return Err(Error::Length);
        }
        for _ in 0..count {
            self.body_item()?;
        }
        self.text()?;
        let natural = self.byte()?;
        if natural & !6 != 0 {
            return Err(Error::Field);
        }
        for bit in [4, 2] {
            if natural & bit != 0 {
                self.bytes(3)?;
            }
        }
        self.consumed(start)
    }

    /// Borrows the prefix of `start` consumed since saving that cursor.
    ///
    /// # Errors
    ///
    /// Rejects a cursor shorter than the remaining input.
    pub(super) fn consumed(&self, start: &'a [u8]) -> Result<&'a [u8], Error> {
        let size = start.len().checked_sub(self.0.len()).ok_or(Error::Length)?;
        start.get(..size).ok_or(Error::Length)
    }
}

/// Validated version-253 descriptor fields borrowing the source for `'a`.
pub(super) struct Descriptor<'a> {
    /// Full encoded descriptor.
    descriptor: &'a [u8],
    /// Encoded identity through the optional model extras.
    before_boosts: &'a [u8],
    /// Voice settings following the perk list.
    after_boosts: &'a [u8],
    /// First name selected by the player.
    forename: &'a str,
    /// Family name selected by the player.
    surname: &'a str,
    /// Gender selector for the model.
    female: bool,
    /// Profession used to validate saved experience.
    pub(super) profession: &'a str,
    /// Selected voice variant.
    pub(super) voice_type: u8,
    /// Perk adjustments in serialized order.
    pub(super) boosts: Vec<(&'a str, i32)>,
}

/// Shared descriptor parsing for character creation and observer introductions.
impl<'a> Descriptor<'a> {
    /// Borrows the forename and surname from the descriptor prefix in `visuals`.
    ///
    /// # Errors
    ///
    /// Rejects an invalid descriptor ID, truncated names or malformed UTF-8.
    pub(super) fn names(visuals: &'a [u8]) -> Result<(&'a str, &'a str), Error> {
        let mut reader = Reader(visuals);
        if reader.int()? < 0 {
            return Err(Error::Field);
        }
        Ok((reader.name()?, reader.name()?))
    }

    /// Consumes one descriptor from `reader`, borrowing the variable-length fields.
    ///
    /// # Errors
    ///
    /// Rejects malformed or truncated fields, unsupported selectors, excessive
    /// counts and duplicate perks. Discard the partially consumed reader on failure.
    pub(super) fn read(reader: &mut Reader<'a>) -> Result<Self, Error> {
        let start = reader.0;
        if reader.int()? < 0 {
            return Err(Error::Field);
        }
        let forename = reader.name()?;
        let surname = reader.name()?;
        reader.text()?;
        let female = match reader.int()? {
            0 => false,
            1 => true,
            _ => return Err(Error::Field),
        };
        let profession = reader.resource()?;
        match reader.int()? {
            0 => {}
            1 => {
                let extras = reader.int()?;
                if !(1..=16).contains(&extras) {
                    return Err(Error::Length);
                }
                for _ in 0..extras {
                    reader.name()?;
                }
            }
            _ => return Err(Error::Field),
        }
        let before_boosts = reader.consumed(start)?;
        let count = reader.int()?;
        if !(0..=64).contains(&count) {
            return Err(Error::Length);
        }
        let mut boosts = Vec::new();
        for _ in 0..count {
            let key = reader.name()?;
            let value = reader.int()?;
            if !(-10..=10).contains(&value) || boosts.iter().any(|(perk, _)| *perk == key) {
                return Err(Error::Field);
            }
            boosts.push((key, value));
        }
        let voice_start = reader.0;
        reader.name()?;
        reader.number(-100.0, 100.0)?;
        let voice_type = u8::try_from(reader.int()?).map_err(|_| Error::Field)?;
        if voice_type > 3 {
            return Err(Error::Field);
        }
        let after_boosts = reader.consumed(voice_start)?;
        let descriptor = reader.consumed(start)?;
        Ok(Self {
            descriptor,
            before_boosts,
            after_boosts,
            forename,
            surname,
            female,
            profession,
            voice_type,
            boosts,
        })
    }
}

/// Parsing for the client-to-server direction only.
impl<'a> CreatePlayer<'a> {
    /// Decodes one reassembled `body` for the primary local player.
    ///
    /// Validated slices borrow the original bytes. Lists have fixed local
    /// upper bounds. See the [module example](crate::create).
    ///
    /// # Errors
    ///
    /// Rejects wrong envelopes, nonzero slots, messages above 16 KiB, invalid
    /// strings or numbers, excessive counts, duplicate perks or traits,
    /// invalid appearance records, truncation and trailing bytes.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        if body.len() > 16 * 1024 {
            return Err(Error::Length);
        }
        let [0x86, 0, 5, slot, tail @ ..] = body else {
            return Err(Error::Message);
        };
        if *slot != 0 {
            return Err(Error::Index);
        }
        let mut reader = Reader(tail);
        let region = reader.name()?;
        let Descriptor {
            descriptor,
            before_boosts,
            after_boosts,
            forename,
            surname,
            female,
            profession,
            voice_type,
            boosts,
        } = Descriptor::read(&mut reader)?;
        let worn = (0..reader.count(32)?)
            .map(|_| reader.worn_item())
            .collect::<Result<Vec<_>, _>>()?;
        let visual = reader.appearance()?;
        let mut traits = Vec::new();
        for _ in 0..reader.count(64)? {
            let value = reader.resource()?;
            if traits.contains(&value) {
                return Err(Error::Field);
            }
            traits.push(value);
        }
        if !reader.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(Self {
            slot: PlayerSlot(*slot),
            region,
            profession,
            forename,
            surname,
            female,
            voice_type,
            descriptor,
            before_boosts,
            after_boosts,
            visual,
            boosts,
            worn,
            traits,
        })
    }
}
