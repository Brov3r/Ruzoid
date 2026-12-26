//! Player state transitions for the two-player Build 42 captures.
//!
//! The decoder validates the tagged fields without instantiating classes or
//! executing scripts. Only [Transition::visual] events are suitable for
//! display without resolving additional world entities or inventory.
//!
//! # Examples
//!
//! ```
//! use protocol::{connected::OnlineId, state::Transition};
//! let body = include_bytes!("../tests/fixtures/services/87-n6183.bin");
//! let event = Transition::decode(body)?;
//! assert!(event.visual());
//! let remote = event.encode(OnlineId(4), [100.0, 100.0, 0.0])?;
//! assert_eq!(Transition::decode(&remote)?.player, OnlineId(4));
//! # Ok::<(), protocol::login::Error>(())
//! ```

use crate::{
    connected::OnlineId,
    create::Reader,
    login::{Error, take},
};

/// One proposed same-floor crossing. See [Transition::climb].
///
/// The two squares differ by exactly one cardinal step. Verify the actor,
/// terrain, obstacle state and landing before allowing any displacement.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Climb {
    /// Origin in whole tiles, including the signed floor.
    pub start: [i32; 3],
    /// Claimed landing in whole tiles on the same floor.
    pub end: [i32; 3],
    /// Window ordinal at the edge owner, or absence for a fence.
    pub window: Option<i16>,
}

/// Collects a possible climb while visiting the unordered parameter table.
///
/// The schema guarantees all required keys occur once. Only the previous
/// state name borrows from the packet for lifetime `'a`.
#[derive(Default)]
struct ClimbFields<'a> {
    /// Starting tile coordinates, in X/Y order.
    start: [i32; 2],
    /// Landing tile coordinates, in X/Y order.
    end: [i32; 2],
    /// Shared signed floor.
    z: i32,
    /// Direction ordinal in the client's eight-direction enumeration.
    direction: i32,
    /// Class from the state reference in the parameter table.
    previous: &'a str,
    /// Object index supplied by a present window reference.
    window: Option<i16>,
    /// A valid field outside the two supported climb variants was encountered.
    unsupported: bool,
}

/// Separates structural field validity from the narrower gameplay subset.
impl ClimbFields<'_> {
    /// Consumes the window positioning block from `r` for the outer `player`.
    ///
    /// # Errors
    ///
    /// Only truncation or a malformed object-presence flag fails decoding.
    /// An absent or inconsistent reference prevents a typed crossing.
    fn positioning(&mut self, r: &mut Reader<'_>, player: OnlineId) -> Result<(), Error> {
        self.start = [r.int()?, r.int()?];
        self.end = [r.int()?, r.int()?];
        self.z = i32::from(i8::from_be_bytes(take(&mut r.0)?));
        let opposite = [r.int()?, r.int()?];
        let [direction] = take(&mut r.0)?;
        self.direction = i32::from(direction);
        let actor = OnlineId(i16::from_be_bytes(take(&mut r.0)?));
        let [kind] = take(&mut r.0)?;
        self.unsupported |= actor != player || kind != 1 || opposite != self.end;
        if flag(r)? {
            let index = i16::from_be_bytes(take(&mut r.0)?);
            let host = [r.int()?, r.int()?];
            let floor = i8::from_be_bytes(take(&mut r.0)?);
            self.window = Some(index);
            self.unsupported |= !(0..=127).contains(&index)
                || i32::from(floor) != self.z
                || host
                    != [
                        self.start[0].max(self.end[0]),
                        self.start[1].max(self.end[1]),
                    ];
        }
        let [flags] = take(&mut r.0)?;
        self.unsupported |= flags != 9;
        Ok(())
    }

    /// Resolves the typed entry when `name`, the sole empty-valued `event`
    /// and the complete movement parameters describe a supported crossing.
    fn resolve(self, name: &str, event: Option<&str>) -> Option<Climb> {
        let known = matches!(
            (name, event, self.previous, self.window),
            (
                "ClimbThroughWindowState",
                Some("EventClimbWindow"),
                "zombie.ai.states.IdleState",
                Some(_)
            ) | (
                "ClimbOverFenceState",
                Some("EventClimbFence"),
                "zombie.ai.states.player.PlayerMovementState",
                None
            )
        );
        if !known || self.unsupported || !(-32..=31).contains(&self.z) {
            return None;
        }
        let [x, y] = self.start;
        let [u, v] = self.end;
        if ![x, y, u, v].into_iter().all(|n| u16::try_from(n).is_ok()) {
            return None;
        }
        // All coordinates fit u16, so signed differences cannot overflow.
        match (self.direction, u - x, v - y) {
            (0, 0, -1) | (2, -1, 0) | (4, 0, 1) | (6, 1, 0) => Some(Climb {
                start: [x, y, self.z],
                end: [u, v, self.z],
                window: self.window,
            }),
            _ => None,
        }
    }
}

/// One structurally valid animation, borrowing the checked state fields from
/// the input for lifetime `'a`. See [the example](crate::state).
#[derive(Clone, Copy)]
pub struct Transition<'a> {
    /// Client claim requiring session validation.
    pub player: OnlineId,
    /// Reported tile coordinates. Never an authorization to move.
    pub position: [f32; 3],
    /// Checked state class without the common package prefix.
    pub name: &'a str,
    /// Whether this transition belongs to a nested state.
    pub substate: bool,
    /// Observed stage, 0 enter, 1 execute or 2 exit.
    pub stage: i32,
    /// Complete immutable state suffix in the original table iteration order.
    suffix: &'a [u8],
    /// Set only after validating all fields for visual delivery.
    visual: bool,
    /// A recognized enter proposal, independent of visual delivery.
    climb: Option<Climb>,
}

/// Fixed schemas for the observed state variants, indexed solely by checked
/// names. Each pair is a required key and its serialization tag. The two
/// variant counts depend on optional action and collision references.
///
/// # Errors
///
/// Rejects an unknown `class` or mismatched field count `n`.
fn schema(class: &str, n: usize) -> Result<&'static [(&'static str, u8)], Error> {
    let fields: &[_] = match class {
        "IdleState" => &[],
        "player.PlayerMovementState" => &[("run", 5), ("sprint", 5)],
        "PlayerAimState" => &[("aim", 5), ("aim_floor", 5), ("aim_floor_distance", 28)],
        "PlayerStrafeState" => &[("aim", 5), ("strafe_speed", 28)],
        "PlayerSitOnGroundState" => &[
            ("fire", 5),
            ("change_anim", 29),
            ("sitgroundanim", 1),
            ("check_fire", 29),
        ],
        "PlayerGetUpState" => &[("iso_direction", 32), ("moving", 5), ("force", 5)],
        "PlayerExtState" => &[("ext", 1), ("ext_playing", 5)],
        "PlayerEmoteState" => &[("playing", 5), ("emote", 1)],
        "PlayerFallDownState" => &[("knocked_down", 5), ("on_floor", 5), ("dead", 5)],
        "FitnessState" => &[
            ("exercise_hand", 1),
            ("exercise_ended", 5),
            ("fitness_finished", 5),
            ("fitness_speed", 28),
            ("exercise_type", 1),
            ("fitness_struggle", 5),
        ],
        "SwipeStatePlayer" => &[
            ("is_throwing", 5),
            ("attacked", 5),
            ("lower_condition", 5),
            ("do_continue_grapple", 5),
            ("grappling_type", 1),
            ("is_grapple_window", 5),
            ("do_grapple", 5),
        ],
        "PlayerActionsState" if n == 5 => &[
            ("reload_speed", 28),
            ("sitonground", 5),
            ("stage", 37),
            ("variables", 38),
            ("override", 5),
        ],
        "PlayerActionsState" => &[
            ("reload_speed", 28),
            ("sitonground", 5),
            ("stage", 37),
            ("variables", 38),
            ("override", 5),
            ("secondary", 1),
        ],
        "BumpedState" if n == 3 => &[("bump_type", 1), ("bump_fall", 5), ("bump_fall_type", 1)],
        "BumpedState" => &[
            ("bump_type", 1),
            ("bump_fall", 5),
            ("bump_fall_type", 1),
            ("character_bump", 35),
            ("character_bump_type", 1),
            ("character_bump_behind", 5),
        ],
        "PlayerSitOnFurnitureState" => &[("dir", 32), ("sit_object", 7), ("before_sit_dir", 1)],
        "OpenWindowState" => &[("window", 7)],
        "ClimbThroughWindowState" => &[
            ("params", 34),
            ("scratched", 5),
            ("outcome", 1),
            ("zombie_on_floor", 5),
            ("prev_state", 33),
        ],
        "ClimbOverFenceState" => &[
            ("start_x", 0),
            ("start_y", 0),
            ("end_x", 0),
            ("end_y", 0),
            ("z", 0),
            ("zombie_on_floor", 5),
            ("sheet_rope", 5),
            ("prev_state", 33),
            ("dir", 32),
            ("scratch", 5),
            ("collidable", 5),
            ("run", 5),
            ("solid_floor", 5),
            ("sprint", 5),
            ("counter", 5),
            ("outcome", 1),
        ],
        _ => return Err(Error::Message),
    };
    if fields.len() != n {
        return Err(Error::Length);
    }
    Ok(fields)
}

/// Consumes one canonical flag from `r`.
///
/// # Errors
///
/// Rejects a missing byte or a value above 1.
fn flag(r: &mut Reader<'_>) -> Result<bool, Error> {
    match take(&mut r.0)? {
        [0] => Ok(false),
        [1] => Ok(true),
        _ => Err(Error::Field),
    }
}

/// Validates the numeric value read from `r`.
///
/// # Errors
///
/// Rejects truncated or non-finite floats.
fn float(r: &mut Reader<'_>) -> Result<f32, Error> {
    let v = f32::from_be_bytes(take(&mut r.0)?);
    v.is_finite().then_some(v).ok_or(Error::Field)
}

/// Reads at most eight named variables from `r`.
///
/// Returns visual eligibility and, for exactly one empty-valued event,
/// its name borrowed from the input for lifetime `'a`.
///
/// # Errors
///
/// Rejects invalid counts, repeated keys or malformed strings.
fn variables<'a>(r: &mut Reader<'a>) -> Result<(bool, Option<&'a str>), Error> {
    let n = usize::try_from(r.int()?).map_err(|_| Error::Length)?;
    let mut keys = [""; 8];
    let mut visual = true;
    let mut sole = None;
    for i in 0..n {
        let key = r.text()?;
        if key.is_empty() || keys.contains(&key) {
            return Err(Error::Field);
        }
        *keys.get_mut(i).ok_or(Error::Length)? = key;
        let value = r.text()?;
        if n == 1 && value.is_empty() {
            sole = Some(key);
        }
        visual &= value.is_empty()
            && matches!(
                key,
                "Turn180Started"
                    | "Turn180TargetChanged"
                    | "EventSitOnGround"
                    | "EventDoExt"
                    | "EventEmote"
                    | "EventFitness"
                    | "EventUpdateFitness"
            );
    }
    Ok((visual, sole))
}

/// Checks the value of `key` using its schema `tag` and advances `r`.
///
/// Collects possible `climb` fields for `player` during that same pass.
/// The previous state reference borrows from the input for lifetime `'a`.
///
/// # Errors
///
/// Rejects invalid lengths, flags, animation literals or numeric ranges.
fn value<'a>(
    r: &mut Reader<'a>,
    key: &str,
    tag: u8,
    player: OnlineId,
    climb: &mut ClimbFields<'a>,
) -> Result<(), Error> {
    match tag {
        0 => {
            let number = r.int()?;
            match key {
                "start_x" => climb.start[0] = number,
                "start_y" => climb.start[1] = number,
                "end_x" => climb.end[0] = number,
                "end_y" => climb.end[1] = number,
                "z" => climb.z = number,
                _ => {}
            }
        }
        1 => {
            let s = r.text()?;
            climb.unsupported |= key == "outcome" && s != "success";
            let valid = match key {
                "sitgroundanim" => matches!(s, "" | "Idle"),
                "exercise_type" => matches!(s, "squats" | "burpees"),
                "exercise_hand" | "grappling_type" => s.is_empty(),
                "ext" => matches!(s, "1" | "2" | "ChewNails"),
                "emote" => matches!(s, "" | "shout" | "wavehi"),
                _ => true,
            };
            if !valid {
                return Err(Error::Field);
            }
        }
        5 => {
            climb.unsupported |= flag(r)? != matches!(key, "run" | "solid_floor");
        }
        7 => {
            if flag(r)? {
                r.bytes(11)?;
            }
        }
        28 => {
            if float(r)?.abs() > 128.0 {
                return Err(Error::Field);
            }
        }
        29 => {
            r.bytes(8)?;
        }
        32 => {
            climb.direction = r.int()?;
            if !(0..=7).contains(&climb.direction) {
                return Err(Error::Field);
            }
        }
        33 => {
            climb.previous = r.text()?;
        }
        34 => climb.positioning(r, player)?,
        35 => {
            r.bytes(2)?;
        }
        37 => {
            if !(0..=2).contains(&r.int()?) {
                return Err(Error::Field);
            }
        }
        38 => {
            variables(r)?;
        }
        _ => return Err(Error::Field),
    }
    Ok(())
}

/// Rejects invalid endpoints and extreme values before delivery.
fn valid_position([x, y, z]: [f32; 3]) -> bool {
    x.abs() <= 1_000_000.0 && y.abs() <= 1_000_000.0 && (-32.0..=32.0).contains(&z)
}

/// Validates known state shapes independently of table key order.
impl<'a> Transition<'a> {
    /// Decodes one complete `body` without heap allocation. See [the example](crate::state).
    ///
    /// # Errors
    ///
    /// Rejects unsupported states or character types, malformed or duplicate
    /// fields, excessive counts, invalid coordinates and trailing data.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let mut r = Reader(body.strip_prefix(&[0x86, 0, 87]).ok_or(Error::Message)?);
        let position = [float(&mut r)?, float(&mut r)?, float(&mut r)?];
        let player = OnlineId(i16::from_be_bytes(take(&mut r.0)?));
        if player.0 < 0 || !valid_position(position) || take::<1>(&mut r.0)? != [1] {
            return Err(Error::Field);
        }
        let suffix = r.0;
        let name = r
            .text()?
            .strip_prefix("zombie.ai.states.")
            .ok_or(Error::Field)?;
        let substate = flag(&mut r)?;
        let n = usize::try_from(r.int()?).map_err(|_| Error::Length)?;
        let fields = schema(name, n)?;
        let mut candidate = ClimbFields::default();
        let mut seen = 0_u32;
        for _ in fields {
            if take::<1>(&mut r.0)? != [1] {
                return Err(Error::Field);
            }
            let key = r.text()?;
            let [tag] = take(&mut r.0)?;
            let index = fields
                .iter()
                .position(|pair| *pair == (key, tag))
                .ok_or(Error::Field)?;
            let mask = 1_u32 << index;
            if seen & mask != 0 {
                return Err(Error::Field);
            }
            seen |= mask;
            value(&mut r, key, tag, player, &mut candidate)?;
        }
        let (events, sole) = variables(&mut r)?;
        let stage = r.int()?;
        if !r.0.is_empty() || !(0..=2).contains(&stage) {
            return Err(Error::Length);
        }
        let visual = events
            && stage != 1
            && matches!(
                name,
                "IdleState"
                    | "player.PlayerMovementState"
                    | "PlayerAimState"
                    | "PlayerStrafeState"
                    | "PlayerSitOnGroundState"
                    | "PlayerGetUpState"
                    | "PlayerExtState"
                    | "PlayerEmoteState"
                    | "FitnessState"
            );
        Ok(Self {
            climb: if stage == 0 && !substate {
                candidate.resolve(name, sole)
            } else {
                None
            },
            position,
            player,
            name,
            substate,
            stage,
            suffix,
            visual,
        })
    }

    /// Returns whether the immutable fields describe a standalone visual
    /// transition suitable for a known neighbor. See [the example](crate::state).
    pub fn visual(&self) -> bool {
        self.visual
    }

    /// Returns a simple window or running fence entry, if fully recognized.
    ///
    /// The result describes the claim at decode time. It does not check
    /// [the reported position](Self::position), establish permission to
    /// cross, or confirm that the actor completed the animation.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::state::Transition;
    /// let body = include_bytes!("../tests/fixtures/services/87-m9890.bin");
    /// let entry = Transition::decode(body)?;
    /// assert_eq!(entry.climb().and_then(|c| c.window), Some(2));
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn climb(&self) -> Option<Climb> {
        self.climb
    }

    /// Rebuilds the transition at the accepted `position` for `player`.
    ///
    /// Preserves the validated original state, flags and field order. This
    /// does not grant permission to apply gameplay effects. See [the example](crate::state).
    ///
    /// # Errors
    ///
    /// Rejects a negative identity or invalid coordinates.
    pub fn encode(&self, player: OnlineId, position: [f32; 3]) -> Result<Vec<u8>, Error> {
        if player.0 < 0 || !valid_position(position) {
            return Err(Error::Field);
        }
        let mut out = Vec::with_capacity(self.suffix.len() + 18);
        out.extend([0x86, 0, 87]);
        for v in position {
            out.extend(v.to_be_bytes())
        }
        out.extend(player.0.to_be_bytes());
        out.push(1);
        out.extend(self.suffix);
        Ok(out)
    }
}
