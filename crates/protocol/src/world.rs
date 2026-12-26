//! Outbound world setup for a vanilla dedicated no-Steam connection.
//!
//! The application supplies world values. Only the first details part varies
//! by connection. All lengths are derived from the encoded records.
//!
//! # Examples
//!
//! ```
//! use protocol::{login::RegionId, world::spawn_region};
//! let jobs = vec![("unemployed".to_owned(), vec![[10745, 9412, 0]])];
//! let packet = spawn_region(RegionId(1), "Muldraugh, KY", &jobs)?;
//! assert_eq!(packet[2], 0x75);
//! # Ok::<(), protocol::login::Error>(())
//! ```
use crate::{
    connected::GameTime,
    login::{Error, PART_SIZE, RegionId},
};

/// Maximum reassembled message supported at the smallest RakNet MTU.
const REGION_LIMIT: usize = 64 * (576 - 60);
/// Keep the entire transfer below the game's PartDataACK threshold.
const WINDOW: usize = 204800;

/// Big-endian writer for the fixed set of fields used by world setup.
#[derive(Default)]
pub(crate) struct Writer(
    /// Bytes in transmission order.
    pub(crate) Vec<u8>,
);

/// Wire primitives shared by the table and dictionary encoders.
impl Writer {
    /// Appends signed `value` in network order.
    pub(crate) fn int(&mut self, value: i32) {
        self.0.extend(value.to_be_bytes());
    }

    /// Appends `size` as a signed 32-bit count.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable counts before writing.
    fn count(&mut self, size: usize) -> Result<(), Error> {
        self.int(i32::try_from(size).map_err(|_| Error::Length)?);
        Ok(())
    }

    /// Appends `value` as a nonnegative 16-bit index or byte length.
    ///
    /// # Errors
    ///
    /// Rejects values above 32767 before writing.
    fn short(&mut self, value: usize) -> Result<(), Error> {
        self.0.extend(
            i16::try_from(value)
                .map_err(|_| Error::Length)?
                .to_be_bytes(),
        );
        Ok(())
    }

    /// Appends a UTF-8 byte count and `text` without a terminator.
    ///
    /// # Errors
    ///
    /// Rejects lengths beyond a signed short.
    pub(crate) fn utf(&mut self, text: &str) -> Result<(), Error> {
        self.short(text.len())?;
        self.0.extend(text.as_bytes());
        Ok(())
    }

    /// Appends `text` as a tagged Kahlua key or value.
    ///
    /// # Errors
    ///
    /// Fails after writing the tag if the string is too long.
    fn string(&mut self, text: &str) -> Result<(), Error> {
        self.0.push(0);
        self.utf(text)
    }

    /// Appends `value` as a tagged Lua number.
    fn number(&mut self, value: f64) {
        self.0.push(1);
        self.0.extend(value.to_be_bytes());
    }

    /// Opens a nested table containing `pairs` entries.
    ///
    /// # Errors
    ///
    /// Fails after writing the tag if the count overflows.
    fn table(&mut self, pairs: usize) -> Result<(), Error> {
        self.0.push(2);
        self.count(pairs)
    }

    /// Appends an ordered list of UTF `options` with a pair count.
    ///
    /// # Errors
    ///
    /// Fails on unrepresentable counts, names or values.
    fn options(&mut self, options: &[(String, String)]) -> Result<(), Error> {
        self.count(options.len())?;
        for (name, value) in options {
            self.utf(name)?;
            self.utf(value)?;
        }
        Ok(())
    }
}

/// Encodes one complete region with a one-based `id` and map `name`.
///
/// Each entry in `professions` pairs a profession with ordered XYZ points.
/// See the [module example](crate::world).
///
/// # Errors
///
/// Rejects invalid indices, empty names or lists, overlong strings and
/// regions too large for one reliable fragmented message.
pub fn spawn_region(
    id: RegionId,
    name: &str,
    professions: &[(String, Vec<[i32; 3]>)],
) -> Result<Vec<u8>, Error> {
    if !(1..=4).contains(&id.0) || name.is_empty() || professions.is_empty() {
        return Err(Error::Index);
    }
    let mut w = Writer(vec![0x86, 0, 0x75]);
    w.0.extend(id.0.to_be_bytes());
    w.int(3);
    w.string("name")?;
    w.string(name)?;
    w.string("file")?;
    w.string(&format!("media/maps/{name}/spawnpoints.lua"))?;
    w.string("points")?;
    w.table(professions.len())?;
    for (job, points) in professions {
        if job.is_empty() || points.is_empty() {
            return Err(Error::Field);
        }
        w.string(job)?;
        w.table(points.len())?;
        for (index, point) in points.iter().enumerate() {
            w.number(f64::from(u32::try_from(index).map_err(|_| Error::Length)?) + 1.0);
            w.table(3)?;
            for (key, value) in ["posX", "posY", "posZ"].into_iter().zip(point) {
                w.string(key)?;
                w.number(f64::from(*value));
            }
            if w.0.len() > REGION_LIMIT {
                return Err(Error::Length);
            }
        }
    }
    Ok(w.0)
}

/// Borrowed vanilla names in registry ID order. See [ConnectionDetails].
pub struct Dictionary<'a> {
    /// Base item short names starting at ID zero.
    pub items: &'a [String],
    /// Base entity short names following the item IDs.
    pub entities: &'a [String],
    /// Erosion object names in their independent byte ID space.
    pub objects: &'a [String],
    /// Sprite configuration names and signed 64-bit version bit patterns.
    pub sprites: &'a [(String, i64)],
    /// Sprite overlay configuration names and signed 64-bit versions.
    pub overlays: &'a [(String, i64)],
}

/// Appends a named script `register` with its own local ID space to `w`.
///
/// # Errors
///
/// Rejects lengths, names or indices beyond the wire limits.
/// An error invalidates the partial buffer.
fn scripts(w: &mut Writer, name: &str, register: &[(String, i64)]) -> Result<(), Error> {
    w.utf(name)?;
    let mut block = Writer::default();
    block.short(register.len())?;
    block.count(register.len())?;
    for (id, (script, version)) in register.iter().enumerate() {
        block.0.push(3);
        block.short(id)?;
        block.0.extend(version.to_be_bytes());
        block.utf(script)?;
    }
    w.count(block.0.len())?;
    w.0.extend(block.0);
    Ok(())
}

/// Serialization of the vanilla registry without a retained source file.
impl Dictionary<'_> {
    /// Returns the dictionary including the network end marker.
    ///
    /// # Errors
    ///
    /// Rejects invalid counts, ID overflow or unrepresentable names.
    fn encode(&self) -> Result<Vec<u8>, Error> {
        let mut w = Writer::default();
        w.int(1);
        w.short(
            self.items
                .len()
                .checked_add(self.entities.len())
                .ok_or(Error::Length)?,
        )?;
        w.0.push(u8::try_from(self.objects.len()).map_err(|_| Error::Length)?);
        w.int(0);
        for name in ["pz-vanilla", "Base"] {
            w.int(1);
            w.utf(name)?;
        }
        let mut next = 0;
        for names in [self.items, self.entities] {
            w.count(names.len())?;
            for name in names {
                w.short(next)?;
                next += 1;
                w.0.push(0);
                w.utf(name)?;
                w.0.push(2);
            }
        }
        w.count(self.objects.len())?;
        for (id, name) in self.objects.iter().enumerate() {
            w.0.push(u8::try_from(id).map_err(|_| Error::Length)?);
            w.utf(name)?;
        }
        w.int(0);
        w.int(1);
        scripts(&mut w, "Generic", &[])?;
        w.int(3);
        scripts(&mut w, "SpriteConfigs", self.sprites)?;
        scripts(&mut w, "SpriteOverlayConfigs", self.overlays)?;
        scripts(&mut w, "ContextMenuConfigs", &[])?;
        w.utf("DICTIONARY_PACKET_END")?;
        Ok(w.0)
    }
}

/// Parameters for a new Apocalypse world. See [ConnectionDetails].
pub struct InitialState {
    /// World reset identifier, also advertised in the public options.
    pub reset_id: i32,
    /// Last world reset in Unix seconds.
    pub last_wipe: u32,
    /// Emergency broadcast frequency in kHz.
    pub frequency: u32,
    /// Fully qualified poisonous berry type.
    pub berry: String,
    /// Fully qualified poisonous mushroom type.
    pub mushroom: String,
}

/// Appends the ordinary user role shared by world setup and player admission to `w`.
///
/// # Errors
///
/// Propagates an unrepresentable role name or description after any earlier fields.
pub(crate) fn user_role(w: &mut Writer) -> Result<(), Error> {
    w.utf("user")?;
    w.utf("Have no capabilities.")?;
    for component in [0.9f32, 0.9, 0.9, 1.0] {
        w.0.extend(component.to_be_bytes());
    }
    w.int(2000);
    w.0.extend([1, 1, 1]);
    Ok(())
}

/// Appends the validated clock `time` and its dynamic radio table to `w`.
///
/// # Errors
///
/// Returns an error on unrepresentable strings or table lengths.
pub(crate) fn game_time(w: &mut Writer, time: &GameTime) -> Result<(), Error> {
    w.0.extend(1.0f32.to_be_bytes());
    w.int(time.nights_survived);
    w.int(750);
    w.0.extend(time.previous_hour.to_be_bytes());
    w.0.extend(time.hour.to_be_bytes());
    for value in [time.day, time.month, time.year, 0, 0, 0] {
        w.int(value);
    }
    w.0.push(1);
    w.int(2);
    w.string("dynamicRadio")?;
    w.table(1)?;
    w.number(1.0);
    w.table(6)?;
    w.string("name")?;
    w.string("Automated Emergency Broadcast System")?;
    w.string("freq")?;
    w.number(f64::from(time.frequency));
    w.string("category")?;
    w.string("Emergency")?;
    w.string("uuid")?;
    w.string("EMRG-711984")?;
    w.string("register")?;
    w.0.extend([3, 1]);
    w.string("airCounterMultiplier")?;
    w.number(1.0);
    w.string("lastWipe")?;
    w.number(f64::from(time.last_wipe));
    Ok(())
}

/// Writes the new-world erosion seeds, counters and Kentucky climate to `w`.
fn erosion(w: &mut Writer) {
    for value in [
        16, 32, 64, 96, 128, 144, 196, 255, 0, 200, 125, 50, 288, 0, 0, 0, 38, 25, 0, 7, 31,
    ] {
        w.int(value);
    }
    w.0.extend(12.5f32.to_be_bytes());
    for seed in [64, 128, 255] {
        w.int(seed);
    }
    for rainfall in [
        0.39f32, 0.35, 0.39, 0.4, 0.35, 0.37, 0.29, 0.26, 0.23, 0.23, 0.30, 0.32,
    ] {
        w.0.extend(rainfall.to_be_bytes());
    }
}

/// Writes the empty initial global object systems to `w`.
///
/// # Errors
///
/// Propagates table and string encoding failures.
fn globals(w: &mut Writer) -> Result<(), Error> {
    w.0.push(5);
    for name in ["campfire", "farming", "feedingTrough", "trap", "rainbarrel"] {
        w.utf(name)?;
        w.0.push(1);
        w.int(if name == "farming" { 2 } else { 1 });
        if name == "farming" {
            w.string("hoursElapsed")?;
            w.number(0.0);
        }
        w.string("_objects")?;
        w.table(0)?;
    }
    Ok(())
}

/// Inputs for a vanilla user connection with no coop host, mods or Workshop.
///
/// Public `options` must be selected by the caller. Never pass a private
/// configuration or credentials here.
///
/// # Examples
///
/// ```
/// use protocol::world::{ConnectionDetails, Dictionary, InitialState, Slot};
/// let items = vec!["MedicalBag".to_owned(); 80];
/// let start = InitialState {
///     last_wipe: 1700000000, frequency: 96400, reset_id: 20,
///     berry: "Base.BerryGeneric2".into(), mushroom: "Base.MushroomGeneric1".into(),
/// };
/// let details = ConnectionDetails {
///     capacity: 8, options: &[], sandbox: &[], state: &start,
///     dictionary: Dictionary { items: &items, entities: &[], objects: &[],
///         sprites: &[], overlays: &[] },
/// }.encode()?;
/// let first = details.part(0, Slot(2))?;
/// assert_eq!(first[17 + 6], 2);
/// assert!(details.dictionary_bytes().ends_with(b"DICTIONARY_PACKET_END"));
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub struct ConnectionDetails<'a> {
    /// Effective player limit in the range 1 through 128.
    pub capacity: u8,
    /// Explicit public server settings, in transmission order.
    pub options: &'a [(String, String)],
    /// Flattened Apocalypse settings, including dotted nested keys.
    pub sandbox: &'a [(String, String)],
    /// Persisted initial conditions for this world.
    pub state: &'a InitialState,
    /// Local vanilla registry for the target build.
    pub dictionary: Dictionary<'a>,
}

/// Construction of an immutable transfer shared by all authenticated peers.
impl ConnectionDetails<'_> {
    /// Returns a pre-encoded block for the supplied world. See [ConnectionDetails].
    ///
    /// # Errors
    ///
    /// Rejects invalid capacity, unrepresentable fields and blocks outside
    /// the supported single-window multipart range.
    pub fn encode(&self) -> Result<Parts, Error> {
        if !(1..=128).contains(&self.capacity) {
            return Err(Error::Index);
        }
        let mut w = Writer::default();
        w.0.push(0);
        w.int(i32::from(self.capacity));
        w.0.extend([0, 0]);
        user_role(&mut w)?;
        w.utf("Muldraugh, KY")?;
        w.int(0);
        for coord in [10745, 9412, 0] {
            w.int(coord);
        }
        w.options(self.options)?;
        w.0.extend(b"SAND");
        w.int(253);
        w.int(6);
        w.options(self.sandbox)?;
        w.utf("Apocalypse")?;
        game_time(&mut w, &GameTime::initial(self.state))?;
        erosion(&mut w);
        globals(&mut w)?;
        w.int(self.state.reset_id);
        w.utf(&self.state.berry)?;
        w.utf(&self.state.mushroom)?;
        let dictionary = self.dictionary.encode()?;
        w.count(dictionary.len())?;
        let dictionary_start = w.0.len();
        w.0.extend(dictionary);
        if w.0.len() <= PART_SIZE || w.0.len() >= WINDOW {
            return Err(Error::Part);
        }
        Ok(Parts {
            bytes: w.0,
            dictionary_start,
            capacity: self.capacity,
        })
    }
}

/// Zero-based connection slot, distinct from a local player slot. See [ConnectionDetails].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Slot(
    /// Slot number strictly below the advertised capacity.
    pub u8,
);

/// Shared world payload with connection-specific framing. See [ConnectionDetails].
pub struct Parts {
    /// Entire unframed block with slot zero reserved at offset six.
    bytes: Vec<u8>,
    /// Offset just after the length prefix of the final field, set during encoding.
    dictionary_start: usize,
    /// Maximum simultaneous connections advertised in this block.
    capacity: u8,
}

/// Bounded random access to a complete RequestData transfer.
impl Parts {
    /// Borrows the exact world dictionary including its end marker.
    ///
    /// The slice excludes the length prefix and all connection-specific fields.
    /// Its start is recorded when the immutable block is built. See [ConnectionDetails].
    pub fn dictionary_bytes(&self) -> &[u8] {
        &self.bytes[self.dictionary_start..]
    }

    /// Returns the number of game messages, including the tail. See [ConnectionDetails].
    pub fn count(&self) -> usize {
        self.bytes.len().div_ceil(PART_SIZE)
    }

    /// Returns one owned game message for zero-based `index` and `slot`.
    ///
    /// The caller can reuse this block across connections. See [ConnectionDetails].
    ///
    /// # Errors
    ///
    /// Rejects out-of-range slots or indices before slicing the block.
    pub fn part(&self, index: usize, slot: Slot) -> Result<Vec<u8>, Error> {
        if slot.0 >= self.capacity {
            return Err(Error::Index);
        }
        if index >= self.count() {
            return Err(Error::Part);
        }
        let offset = index * PART_SIZE;
        let part = self
            .bytes
            .get(offset..(offset + PART_SIZE).min(self.bytes.len()))
            .ok_or(Error::Part)?;
        let mut w = Writer(Vec::with_capacity(17 + part.len()));
        w.0.extend([0x86, 0, 0x2b, 3, 0]);
        for length in [self.bytes.len(), offset, part.len()] {
            w.count(length)?;
        }
        w.0.extend(part);
        if index == 0 {
            *w.0.get_mut(17 + 6).ok_or(Error::Part)? = slot.0;
        }
        Ok(w.0)
    }
}
