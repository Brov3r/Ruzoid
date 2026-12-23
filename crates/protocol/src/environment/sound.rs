//! Noise reports for simulation and standalone sound playback.
use super::{Error, check, fields, finish, flag, online};
use crate::{connected::OnlineId, cooperative::ZombieId, login::take, world::Writer};

/// Validates the whole-tile coordinates `x`, `y` and floor `z`.
///
/// # Errors
///
/// Rejects a tile outside the supported world.
fn tile([x, y, z]: [i32; 3]) -> Result<(), Error> {
    check((0..65536).contains(&x) && (0..65536).contains(&y) && (-32..=31).contains(&z))
}

/// A character associated with a world noise. See [`WorldSoundPacket`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SoundSource {
    /// No character, represented by ID −1 and type zero.
    Unknown,
    /// Type one character.
    Player(
        /// Online source player.
        OnlineId,
    ),
    /// Type two character.
    Zombie(
        /// Nonnegative zombie identity.
        ZombieId,
    ),
}

/// Character identity and its associated discriminator.
impl SoundSource {
    /// Returns the wire identity and character type.
    ///
    /// # Errors
    ///
    /// Rejects unaddressable players and negative zombie IDs.
    fn parts(self) -> Result<(i16, u8), Error> {
        match self {
            Self::Unknown => Ok((-1, 0)),
            Self::Player(player) => Ok((online(player.0)?.0, 1)),
            Self::Zombie(zombie) if zombie.0 >= 0 => Ok((zombie.0, 2)),
            Self::Zombie(_) => Err(Error::Field),
        }
    }
}

/// A world noise report, distinct from standalone [`PlayWorldSound`].
///
/// The sender's authority, propagation range and gameplay impact require
/// separate simulation checks. Never treat a claimed source as proof of identity.
///
/// # Examples
///
/// ```
/// use protocol::environment::{Error, PlayWorldSound, SoundSource, WorldSoundPacket};
/// let noise = WorldSoundPacket {
///     position: [1200, 3400, 0], radius: 4, volume: 21, stress_humans: false,
///     zombie_ignore_distance: 0.0, stress_modifier: 1.0, repeating: true,
///     source: SoundSource::Unknown,
/// };
/// assert_eq!(WorldSoundPacket::decode(&noise.encode()?)?, noise);
/// let cue = PlayWorldSound { position: noise.position, name: "SampleSound" };
/// let body = cue.encode()?;
/// assert_eq!(PlayWorldSound::decode(&body)?, cue);
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldSoundPacket {
    /// Whole X, Y and Z world tiles.
    pub position: [i32; 3],
    /// Nonnegative reported range in tiles.
    pub radius: i32,
    /// Nonnegative loudness in simulation units.
    pub volume: i32,
    /// Whether this noise stresses humans.
    pub stress_humans: bool,
    /// Nonnegative distance in tiles at which zombies ignore the noise.
    pub zombie_ignore_distance: f32,
    /// Nonnegative multiplier for the stress effect.
    pub stress_modifier: f32,
    /// Whether the source repeats the sound.
    pub repeating: bool,
    /// Character responsible for the sound, if supplied.
    pub source: SoundSource,
}

/// Both directions of game ID 180 with animal stress off and zombie stress on.
impl WorldSoundPacket {
    /// Reads one noise from `body` and checks redundant source flags. See [`WorldSoundPacket`].
    ///
    /// # Errors
    ///
    /// Rejects other messages, inconsistent lengths, invalid tiles or flags,
    /// inconsistent identities and negative or nonfinite sound parameters.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut input = fields(body, 180)?;
        let position = [input.int()?, input.int()?, input.int()?];
        tile(position)?;
        let radius = input.int()?;
        let volume = input.int()?;
        check(radius >= 0 && volume >= 0)?;
        let stress_humans = flag(&mut input)?;
        let zombie_ignore_distance = input.number(0.0, f32::MAX)?;
        let stress_modifier = input.number(0.0, f32::MAX)?;
        let zombie = flag(&mut input)?;
        let repeating = flag(&mut input)?;
        check(input.bytes(2)? == [0, 1])?;
        let id = i16::from_be_bytes(take(&mut input.0)?);
        let source = match (zombie, id, take(&mut input.0)?) {
            (false, -1, [0]) => SoundSource::Unknown,
            (false, _, [1]) => SoundSource::Player(online(id)?),
            (true, 0.., [2]) => SoundSource::Zombie(ZombieId(id)),
            _ => return Err(Error::Field),
        };
        finish(input)?;
        Ok(Self {
            position,
            radius,
            volume,
            stress_humans,
            zombie_ignore_distance,
            stress_modifier,
            repeating,
            source,
        })
    }

    /// Builds a noise report using the observed stress flags. See [`WorldSoundPacket`].
    ///
    /// # Errors
    ///
    /// Rejects invalid tiles or character IDs and negative or nonfinite noise fields.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        tile(self.position)?;
        check(self.radius >= 0 && self.volume >= 0)?;
        let (id, kind) = self.source.parts()?;
        let mut out = Writer(Vec::with_capacity(39));
        out.0.extend([0x86, 0, 180]);
        for n in self.position {
            out.int(n);
        }
        out.int(self.radius);
        out.int(self.volume);
        out.0.push(u8::from(self.stress_humans));
        for n in [self.zombie_ignore_distance, self.stress_modifier] {
            check(n.is_finite() && n >= 0.0)?;
            out.0.extend(n.to_be_bytes());
        }
        out.0
            .extend([u8::from(kind == 2), u8::from(self.repeating), 0, 1]);
        out.0.extend(id.to_be_bytes());
        out.0.push(kind);
        Ok(out.0)
    }
}

/// A player's shout with animal and zombie stress enabled.
///
/// The vocal cue and simulation noise are separate envelopes in run V.
/// Only this exact noise profile permits both stress flags. The owner
/// must bind the player and tile to the current session.
///
/// # Examples
///
/// ```
/// use protocol::{connected::OnlineId, environment::Shout};
/// let shout = Shout { player: OnlineId(4), position: [10, 11, 0] };
/// assert_eq!(Shout::decode(&shout.encode()?)?, shout);
/// let cue = Shout::voice(shout.player)?;
/// assert_eq!(Shout::speaker(&cue)?, shout.player);
/// # Ok::<(), protocol::login::Error>(())
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Shout {
    /// Claimed character source.
    pub player: OnlineId,
    /// Whole world tile X, Y and floor.
    pub position: [i32; 3],
}

/// Exact V2107 shout forms. See [`Shout`].
impl Shout {
    /// Reads the player and source tile from a complete noise `body`.
    ///
    /// # Errors
    ///
    /// Rejects different noise parameters, malformed envelopes and invalid identities.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut r = fields(body, 180)?;
        let position = [r.int()?, r.int()?, r.int()?];
        tile(position)?;
        check(r.int()? == 30 && r.int()? == 30 && !flag(&mut r)?)?;
        check(r.int()? == 0 && r.int()? == 1.0_f32.to_bits().cast_signed())?;
        check(r.bytes(4)? == [0, 0, 1, 1])?;
        let player = online(i16::from_be_bytes(take(&mut r.0)?))?;
        check(r.0 == [1])?;
        Ok(Self { player, position })
    }

    /// Builds the noise envelope with fixed radius, volume, stress and source type.
    ///
    /// # Errors
    ///
    /// Rejects invalid world tiles or player IDs.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        tile(self.position)?;
        online(self.player.0)?;
        let mut w = Writer(Vec::with_capacity(39));
        w.0.extend([0x86, 0, 180]);
        for coord in self.position {
            w.int(coord);
        }
        w.int(30);
        w.int(30);
        w.0.push(0);
        w.0.extend(0.0_f32.to_be_bytes());
        w.0.extend(1.0_f32.to_be_bytes());
        w.0.extend([0, 0, 1, 1]);
        w.0.extend(self.player.0.to_be_bytes());
        w.0.push(1);
        Ok(w.0)
    }

    /// Returns the player of a complete `ShoutHey` playback `body`.
    ///
    /// # Errors
    ///
    /// Rejects other cue names, flags, attachments, invalid players and malformed lengths.
    pub fn speaker(body: &[u8]) -> Result<OnlineId, Error> {
        let mut r = fields(body, 177)?;
        check(take::<1>(&mut r.0)? == [2])?;
        let player = online(i16::from_be_bytes(take(&mut r.0)?))?;
        check(r.text()? == "ShoutHey" && r.0 == [2])?;
        Ok(player)
    }

    /// Builds a `ShoutHey` playback envelope for authenticated `player`.
    ///
    /// # Errors
    ///
    /// Rejects invalid player IDs or unrepresentable sound names.
    pub fn voice(player: OnlineId) -> Result<Vec<u8>, Error> {
        online(player.0)?;
        let mut w = Writer(vec![0x86, 0, 177, 2]);
        w.0.extend(player.0.to_be_bytes());
        w.utf("ShoutHey")?;
        w.0.push(2);
        Ok(w.0)
    }
}

/// Standalone sound cue with no object index. See [`WorldSoundPacket`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlayWorldSound<'a> {
    /// Whole X, Y and Z world tiles.
    pub position: [i32; 3],
    /// Sound key borrowed for `'a`, limited to 128 ASCII letters, digits or underscores.
    pub name: &'a str,
}

/// Both directions of game ID 183 with standalone index −1.
impl<'a> PlayWorldSound<'a> {
    /// Checks the tile and key without accessing any asset.
    ///
    /// # Errors
    ///
    /// Rejects invalid coordinates and empty, excessive or disallowed keys.
    fn validate(self) -> Result<(), Error> {
        tile(self.position)?;
        check(
            (1..=128).contains(&self.name.len())
                && self
                    .name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_'),
        )
    }

    /// Borrows the cue from `body` for `'a`. See [`WorldSoundPacket`].
    ///
    /// # Errors
    ///
    /// Rejects other messages, size mismatches, invalid tiles and keys or an indexed sound.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let mut input = fields(body, 183)?;
        let x = input.int()?;
        let y = input.int()?;
        let z = i8::from_be_bytes(take(&mut input.0)?);
        let name = input.text()?;
        check(input.int()? == -1)?;
        finish(input)?;
        let cue = Self {
            position: [x, y, i32::from(z)],
            name,
        };
        cue.validate()?;
        Ok(cue)
    }

    /// Builds a standalone cue using a signed one-byte floor. See [`WorldSoundPacket`].
    ///
    /// # Errors
    ///
    /// Rejects invalid tiles and empty, excessive or disallowed keys.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        self.validate()?;
        let [x, y, z] = self.position;
        let mut out = Writer(vec![0x86, 0, 183]);
        out.int(x);
        out.int(y);
        out.0
            .extend(i8::try_from(z).map_err(|_| Error::Field)?.to_be_bytes());
        out.utf(self.name)?;
        out.int(-1);
        Ok(out.0)
    }
}
