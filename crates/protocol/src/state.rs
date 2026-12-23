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

/// Reads at most eight named variables from `r`, returning whether all are
/// recognized empty-valued visual events for the supported substates.
///
/// # Errors
///
/// Rejects invalid counts, repeated keys or malformed strings.
fn variables(r: &mut Reader<'_>) -> Result<bool, Error> {
    let n = usize::try_from(r.int()?).map_err(|_| Error::Length)?;
    let mut keys = [""; 8];
    let mut visual = true;
    for i in 0..n {
        let key = r.text()?;
        if key.is_empty() || keys.contains(&key) {
            return Err(Error::Field);
        }
        *keys.get_mut(i).ok_or(Error::Length)? = key;
        let value = r.text()?;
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
    Ok(visual)
}

/// Checks the value of `key` using its schema `tag` and advances `r`.
///
/// # Errors
///
/// Rejects invalid lengths, flags, animation literals or numeric ranges.
fn value(r: &mut Reader<'_>, key: &str, tag: u8) -> Result<(), Error> {
    match tag {
        0 => {
            r.int()?;
        }
        1 => {
            let s = r.text()?;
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
            flag(r)?;
        }
        7 | 34 => {
            if tag == 34 {
                r.bytes(29)?;
            }
            if flag(r)? {
                r.bytes(11)?;
            }
            if tag == 34 {
                r.bytes(1)?;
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
            if !(0..=7).contains(&r.int()?) {
                return Err(Error::Field);
            }
        }
        33 => {
            r.text()?;
        }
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
            value(&mut r, key, tag)?;
        }
        let events = variables(&mut r)?;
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
