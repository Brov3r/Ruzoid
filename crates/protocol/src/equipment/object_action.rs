//! Strict argument matching for captured object and ground requests in ID 122.

use super::*;

/// Requested interaction on a stationary object. See [`Packet::object_action`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObjectActionKind {
    /// Toggle a curtain, with the target class resolved separately by the world.
    Curtain,
    /// Open or close a building window according to its current state.
    Window,
    /// Toggle a stationary radio device with no secondary item.
    RadioPower,
    /// Request removal of the sheet on a curtain or its host.
    RemoveSheet,
    /// Drink directly from a stationary source reported as untainted by the client.
    Drink,
    /// Switch the current activation state of a stove.
    Stove,
    /// Switch a light without modifying its components.
    Light,
    /// Remove an existing light bulb without providing an item.
    RemoveBulb,
}

/// A checked request address, without authority to edit the map or issue loot.
///
/// See [`Packet::object_action`] for decoding and the authenticated actor check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ObjectAction {
    /// Nonzero reference in the sender's timed action sequence.
    pub action: ActionId,
    /// Exact client action and supported mode.
    pub kind: ObjectActionKind,
    /// Tile coordinates and signed floor of the named object.
    pub square: [i32; 3],
    /// Nonnegative index in that square's object list.
    pub index: i16,
}

/// A bare-handed plowing request addressing a tile. See [`Packet::plow_action`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PlowAction {
    /// Nonzero timed reference from the primary slot.
    pub action: ActionId,
    /// Ground coordinates in tiles and signed floor.
    pub square: [i32; 3],
}

/// Checks the common table entry in `r` identifying the authenticated `player`.
///
/// # Errors
///
/// Rejects foreign or missing identities, non-primary indices and unexpected tags.
fn character(r: &mut Reader<'_>, player: OnlineId) -> Result<(), Error> {
    argument(r, "character", 8)?;
    check((0..1024).contains(&player.0) && short(r)? == player.0 && byte(r)? == 0)
}

/// Validates the exact observed table after common timed request decoding.
impl Packet<'_> {
    /// Checks the stationary action for the authenticated `player`.
    ///
    /// Returns absence for unrelated packets. A recognized request supplies
    /// only an address. Never infer ownership, object state or permission
    /// from a parsed request.
    ///
    /// # Errors
    ///
    /// Rejects a foreign or invalid character, extra or missing parameters,
    /// unsupported modes, secondary items, non-stationary targets, invalid
    /// coordinates and trailing data in a recognized table.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Packet, Source, ObjectActionKind}};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/equipment/radio-power.bin"));
    /// let packet = Packet::decode(body, Source::Client)?;
    /// let request = packet.object_action(OnlineId(4))?;
    /// assert_eq!(request.map(|r| r.kind), Some(ObjectActionKind::RadioPower));
    /// assert!(packet.object_action(OnlineId(5)).is_err());
    /// # Ok::<(), protocol::equipment::Error>(())
    /// ```
    pub fn object_action(&self, player: OnlineId) -> Result<Option<ObjectAction>, Error> {
        let Self::TimedRequest {
            action,
            kind,
            name,
            arguments,
        } = *self
        else {
            return Ok(None);
        };
        let (kind, key) = match kind {
            "ISOpenCloseCurtain" => (ObjectActionKind::Curtain, "item"),
            "ISOpenCloseWindow" => (ObjectActionKind::Window, "object"),
            "ISRadioAction" => (ObjectActionKind::RadioPower, "device"),
            "ISRemoveSheetAction" => (ObjectActionKind::RemoveSheet, "item"),
            "ISTakeWaterAction" => (ObjectActionKind::Drink, "waterObject"),
            "ISToggleStoveAction" => (ObjectActionKind::Stove, "object"),
            "ISToggleLightAction" => (ObjectActionKind::Light, "object"),
            "ISLightActions" => (ObjectActionKind::RemoveBulb, "lightswitch"),
            _ => return Ok(None),
        };
        check(action.0 != 0 && name.is_empty())?;
        let mut r = Reader(arguments);
        let mode = match kind {
            ObjectActionKind::RadioPower => Some("ToggleOnOff"),
            ObjectActionKind::RemoveBulb => Some("RemoveLightBulb"),
            _ => None,
        };
        let drink = kind == ObjectActionKind::Drink;
        check(r.int()? == if mode.is_some() || drink { 4 } else { 2 })?;
        if let Some(expected) = mode {
            argument(&mut r, "mode", 1)?;
            check(r.text()? == expected)?;
        }
        character(&mut r, player)?;
        if drink {
            argument(&mut r, "item", 27)?;
        }
        argument(&mut r, key, 7)?;
        check(byte(&mut r)? == 1)?;
        let index = index(&mut r)?;
        let square = square(&mut r)?;
        match kind {
            ObjectActionKind::RadioPower => argument(&mut r, "secondaryItem", 27)?,
            ObjectActionKind::RemoveBulb => argument(&mut r, "item", 27)?,
            ObjectActionKind::Drink => {
                argument(&mut r, "waterTaintedCL", 5)?;
                check(!flag(&mut r)?)?;
            }
            _ => {}
        }
        check(r.0.is_empty())?;
        Ok(Some(ObjectAction {
            action,
            kind,
            square,
            index,
        }))
    }

    /// Checks the bare-handed plowing form for `player`, returning absence for other actions.
    ///
    /// This form identifies a tile directly. No object index, tool or farming state
    /// is supplied by the request.
    ///
    /// # Errors
    ///
    /// Rejects wrong owners, incorrect table order, tool references, invalid
    /// coordinates and trailing data in a recognized plowing request.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, equipment::{Packet, Source}};
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/equipment/plow-ground.bin"));
    /// let packet = Packet::decode(body, Source::Client)?;
    /// assert_eq!(packet.plow_action(OnlineId(4))?.map(|v| v.square), Some([1200, 3400, 0]));
    /// # Ok::<(), protocol::equipment::Error>(())
    /// ```
    pub fn plow_action(&self, player: OnlineId) -> Result<Option<PlowAction>, Error> {
        let Self::TimedRequest {
            action,
            kind: "ISPlowAction",
            name,
            arguments,
        } = *self
        else {
            return Ok(None);
        };
        let mut r = Reader(arguments);
        check(action.0 != 0 && name.is_empty() && r.int()? == 3)?;
        character(&mut r, player)?;
        argument(&mut r, "gridSquare", 13)?;
        let square = square(&mut r)?;
        argument(&mut r, "item", 27)?;
        check(r.0.is_empty())?;
        Ok(Some(PlowAction { action, square }))
    }
}
