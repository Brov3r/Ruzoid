//! Narrow SyncIsoObject layouts for a verified window and its host-side curtain.

use super::{Error, Object, Reader, Square, take};

/// An intact, unlocked, full-health pane report. See [WindowReport::decode].
///
/// The report carries no actor or timed action reference. The server
/// must verify an independently authorized, pending local animation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowReport {
    /// Stationary object selected by the report.
    pub object: Object,
    /// Current position of the intact pane.
    pub open: bool,
}

/// Encodes the common square and object header for an ordinary `object`.
///
/// The `state` byte carries the opening only for the curtain `class`.
///
/// # Errors
///
/// Rejects a foreign floor, coordinate or unrepresentable object index.
fn header(object: Object, state: bool, class: u8) -> Result<Vec<u8>, Error> {
    let square = object.square;
    square.validate()?;
    if !(0..=127).contains(&object.index) {
        return Err(Error::Index);
    }
    let mut body = Vec::with_capacity(28);
    body.extend([0x86, 0, 197]);
    body.extend(square.x.to_be_bytes());
    body.extend(square.y.to_be_bytes());
    body.extend(i32::from(square.z).to_be_bytes());
    body.extend([
        u8::try_from(object.index).map_err(|_| Error::Index)?,
        1,
        u8::from(state),
        class,
    ]);
    Ok(body)
}

/// Exact class 26 shape shared by both peers.
impl WindowReport {
    /// Reads one complete client `body` without allocating or authorizing its claims.
    ///
    /// # Errors
    ///
    /// Rejects wrong envelopes, truncated or trailing fields, unsupported
    /// addresses, damage, missing glass, lock flags and noncanonical booleans.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::objects::WindowReport;
    /// let body = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"),
    ///     "/tests/fixtures/terrain-observed/pane-open.bin"));
    /// let pane = WindowReport::decode(body)?;
    /// assert!(pane.open);
    /// assert_eq!(pane.encode()?, body);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let report = Self::decode_world(body)?;
        if report.object.square.z != 0 || !matches!(report.object.index, 2 | 3) {
            return Err(Error::Field);
        }
        Ok(report)
    }

    /// Reads a class 26 `body` preserving signed Z and the complete object ordinal.
    ///
    /// The caller must bind the result to an independently authorized
    /// exact address, actor and pending animation. See [Self::decode]
    /// for the narrower ground-floor example.
    ///
    /// # Errors
    ///
    /// Rejects truncated, padded or out-of-range fields, unsupported class
    /// markers, noncanonical booleans and any lock, damage or health change.
    pub fn decode_world(body: &[u8]) -> Result<Self, Error> {
        let mut reader = Reader(body.strip_prefix(&[0x86, 0, 197]).ok_or(Error::Message)?);
        let square = Square {
            x: reader.int()?,
            y: reader.int()?,
            z: i8::try_from(reader.int()?).map_err(|_| Error::Field)?,
        };
        square.validate()?;
        let [index @ 0..=126, 1, 0, 26, open @ (0 | 1), 0, 0, 0, 0] = take(&mut reader.0)? else {
            return Err(Error::Field);
        };
        if reader.int()? != 50 || !reader.0.is_empty() {
            return Err(Error::Field);
        }
        Ok(Self {
            object: Object {
                square,
                index: i16::from(index),
            },
            open: open == 1,
        })
    }

    /// Builds an authoritative update from committed state. See [Self::decode].
    ///
    /// # Errors
    ///
    /// Rejects out-of-world, elevated and unsupported object addresses.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        if !matches!(self.object.index, 2 | 3) {
            return Err(Error::Index);
        }
        if self.object.square.z != 0 {
            return Err(Error::Field);
        }
        self.encode_world()
    }

    /// Publishes an intact pane at its verified world address.
    ///
    /// Uses the same wire fields as [Self::decode_world]. The supported
    /// index leaves room for a possible curtain. See [Self::decode].
    ///
    /// # Errors
    ///
    /// Rejects coordinates outside the map and ordinals outside 0 through 126.
    pub fn encode_world(self) -> Result<Vec<u8>, Error> {
        if self.object.index > 126 {
            return Err(Error::Index);
        }
        let mut body = header(self.object, false, 26)?;
        body.extend([u8::from(self.open), 0, 0, 0, 0]);
        body.extend(50_i32.to_be_bytes());
        Ok(body)
    }
}

/// Encodes the committed `open` flag of an attached curtain `object`.
///
/// # Errors
///
/// Rejects a foreign floor, unsupported index or invalid coordinate.
///
/// # Examples
///
/// ```
/// use protocol::objects::{curtain_state, Object, Square};
/// let object = Object { square: Square {x: 10720, y: 10630, z: 0}, index: 4 };
/// assert_eq!(curtain_state(object, false)?.len(), 19);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn curtain_state(object: Object, open: bool) -> Result<Vec<u8>, Error> {
    if !matches!(object.index, 3 | 4) {
        return Err(Error::Index);
    }
    if object.square.z != 0 {
        return Err(Error::Field);
    }
    floor_curtain_state(object, open)
}

/// Encodes the `open` position of an attached curtain `object` on any supported floor.
///
/// The caller checks the immediately preceding matching pane and its
/// saved curtain. See [curtain_state] for the ground-floor example.
///
/// # Errors
///
/// Rejects invalid map coordinates and indices outside 1 through 127.
pub fn floor_curtain_state(object: Object, open: bool) -> Result<Vec<u8>, Error> {
    if object.index < 1 {
        return Err(Error::Index);
    }
    header(object, open, 8)
}
