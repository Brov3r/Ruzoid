//! Voice routing, broadcast signals and power updates for world devices.

use super::{Error, Reader, Writer, envelope, require};
use crate::connected::OnlineId;

/// One reported set of voice routing integers. See [Routing].
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Route {
    /// Reported frequency, with zero permitted.
    pub frequency: i32,
    /// Nonnegative reported transmission distance.
    pub distance: i32,
    /// Reported X and Y coordinates in tiles.
    pub position: [i32; 2],
}

/// Bounded routing report without privileged monitoring.
///
/// The caller checks the report against the authoritative equipment and
/// position before forwarding it. The two observed slots fit inline.
///
/// # Examples
///
/// ```
/// use protocol::{connected::OnlineId, login::Error, social::{Request, equipped}};
/// let request = Request::decode(&[0x86, 1, 41, 0, 0, 0, 0, 0], |_| None)?;
/// if let Request::Radio(routing) = request {
///     assert!(routing.is_empty());
///     assert_eq!(routing.routes().count(), 0);
///     assert_eq!(routing.encode(OnlineId(4))?.len(), 10);
/// }
/// assert_eq!(equipped(OnlineId(4))?.len(), 9);
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Routing {
    /// Occupied entries precede absent ones.
    slots: [Option<Route>; 2],
}

/// Checked access to the observed zero-, one- and two-route reports.
impl Routing {
    /// Builds the observed single proximity route from an authoritative XY tile `position`.
    ///
    /// Frequency zero selects local speech. The observed voice distance is
    /// 100 tiles. No additional device or privileged monitoring is enabled.
    ///
    /// # Errors
    ///
    /// Rejects either coordinate outside 0 through 65535.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, social::Routing};
    /// let routes = Routing::proximity([10, 12])?;
    /// assert_eq!(routes.encode(OnlineId(4))?.len(), 26);
    /// # Ok::<(), protocol::login::Error>(())
    /// ```
    pub fn proximity(position: [i32; 2]) -> Result<Self, Error> {
        if position.iter().any(|v| !(0..65536).contains(v)) {
            return Err(Error::Field);
        }
        let route = Route {
            frequency: 0,
            distance: 100,
            position,
        };
        Ok(Self {
            slots: [Some(route), None],
        })
    }

    /// Consumes the client fields from `r` into a fixed-size route table.
    ///
    /// # Errors
    ///
    /// Rejects privileged monitoring, unsupported counts, inconsistent sizes,
    /// negative frequencies or distances and positions outside the world.
    pub(super) fn read(r: &mut Reader<'_>) -> Result<Self, Error> {
        require(r, 0)?;
        let count = match r.int()? {
            0 => 0,
            4 => 1,
            8 => 2,
            _ => return Err(Error::Length),
        };
        if r.0.len() != count * 16 {
            return Err(Error::Length);
        }
        let mut slots = [None; 2];
        for slot in slots.iter_mut().take(count) {
            let frequency = r.int()?;
            let distance = r.int()?;
            let position = [r.int()?, r.int()?];
            if frequency < 0 || distance < 0 || position.iter().any(|v| !(0..65536).contains(v)) {
                return Err(Error::Field);
            }
            *slot = Some(Route {
                frequency,
                distance,
                position,
            });
        }
        Ok(Self { slots })
    }

    /// Returns whether no routes were supplied. See [Routing].
    pub fn is_empty(&self) -> bool {
        self.slots.iter().all(Option::is_none)
    }

    /// Yields the reported routes in original order. See [Routing].
    pub fn routes(&self) -> impl Iterator<Item = Route> {
        self.slots.into_iter().flatten()
    }

    /// Builds the recipient routing envelope using server-assigned `id`. See [Routing].
    ///
    /// # Errors
    ///
    /// Rejects an ID outside the client range or an unrepresentable count.
    pub fn encode(&self, id: OnlineId) -> Result<Vec<u8>, Error> {
        let mut w = remote(297, id)?;
        w.0.push(0);
        w.int(i32::try_from(self.routes().count() * 4).map_err(|_| Error::Length)?);
        for route in self.routes() {
            w.int(route.frequency);
            w.int(route.distance);
            for value in route.position {
                w.int(value);
            }
        }
        Ok(w.0)
    }
}

/// Starts a remote radio envelope with game `code` and validated player `id`.
///
/// # Errors
///
/// Rejects online IDs outside 0 through 1023.
fn remote(code: u16, id: OnlineId) -> Result<Writer, Error> {
    if !(0..=1023).contains(&id.0) {
        return Err(Error::Index);
    }
    let mut w = envelope(code);
    w.0.extend(id.0.to_be_bytes());
    Ok(w)
}

/// Clears the equipped radio list for player `id` on a remote peer. See [Routing].
///
/// # Errors
///
/// Rejects online IDs outside 0 through 1023.
pub fn equipped(id: OnlineId) -> Result<Vec<u8>, Error> {
    let mut w = remote(210, id)?;
    w.int(0);
    Ok(w.0)
}

/// Radio or television broadcast using server-owned text borrowed for `'a`.
///
/// # Examples
///
/// ```
/// use protocol::social::{Wave, power};
/// let signal = Wave {
///     source: [10, 12], channel: 90000, text: "Weather", codes: "",
///     color: [1.0; 3], strength: 10, tv: false,
/// };
/// assert_eq!(signal.encode()?.len(), 46);
/// assert_eq!(power([10, 12, 0], 1, 0.75)?.len(), 26);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub struct Wave<'a> {
    /// Signed source coordinates in the horizontal plane.
    pub source: [i32; 2],
    /// Positive broadcast frequency.
    pub channel: i32,
    /// Present UTF-8 transmission text.
    pub text: &'a str,
    /// Present code string, which can be empty.
    pub codes: &'a str,
    /// Red, green and blue components in the inclusive unit interval.
    pub color: [f32; 3],
    /// Signed signal strength field.
    pub strength: i32,
    /// True for television and false for radio.
    pub tv: bool,
}

/// Encodes the observed broadcast variant with text and codes but no GUID.
impl Wave<'_> {
    /// Returns one complete broadcast envelope. See [Wave].
    ///
    /// # Errors
    ///
    /// Rejects nonpositive frequencies, invalid color components and UTF-8
    /// fields longer than a signed 16-bit byte count.
    pub fn encode(&self) -> Result<Vec<u8>, Error> {
        if self.channel <= 0 || self.color.iter().any(|v| !(0.0..=1.0).contains(v)) {
            return Err(Error::Field);
        }
        let mut w = envelope(292);
        for value in self.source {
            w.int(value);
        }
        w.int(self.channel);
        w.0.push(1);
        w.utf(self.text)?;
        w.0.extend([0, 1]);
        w.utf(self.codes)?;
        for value in self.color {
            w.0.extend(value.to_be_bytes());
        }
        w.int(self.strength);
        w.0.push(u8::from(self.tv));
        Ok(w.0)
    }
}

/// Sets a world device's remaining power `fraction` for a remote peer.
///
/// Supply integer XYZ tile `position` and a nonnegative `object` index
/// in the loaded square. See the [example](Wave).
///
/// # Errors
///
/// Rejects invalid world positions, negative indices and fractions outside 0 through 1.
pub fn power(position: [i32; 3], object: i32, fraction: f32) -> Result<Vec<u8>, Error> {
    if !(0.0..=1.0).contains(&fraction) {
        return Err(Error::Field);
    }
    let mut w = receiver(position, object)?;
    w.0.extend(3_i16.to_be_bytes());
    w.0.extend(fraction.to_be_bytes());
    Ok(w.0)
}

/// Encodes the `on` switch of a stationary receiver at tile `position` and `object` index.
///
/// The remaining charge is reported separately by [power].
///
/// # Errors
///
/// Rejects an invalid tile, floor or negative object index.
///
/// # Examples
///
/// ```
/// let off = protocol::social::radio_switch([10, 12, 0], 1, false)?;
/// assert_eq!(off.len(), 23);
/// # Ok::<(), protocol::login::Error>(())
/// ```
pub fn radio_switch(position: [i32; 3], object: i32, on: bool) -> Result<Vec<u8>, Error> {
    let mut w = receiver(position, object)?;
    w.0.extend(0_i16.to_be_bytes());
    w.0.push(u8::from(on));
    Ok(w.0)
}

/// Starts a world receiver update for `object` at XYZ tile `position`.
///
/// # Errors
///
/// Rejects coordinates outside the map, unsupported floors and negative indices.
fn receiver(position: [i32; 3], object: i32) -> Result<Writer, Error> {
    let [x, y, z] = position;
    if !(0..65536).contains(&x)
        || !(0..65536).contains(&y)
        || !(-32..=31).contains(&z)
        || object < 0
    {
        return Err(Error::Field);
    }
    let mut w = envelope(295);
    w.0.push(1);
    for value in [x, y, z, object] {
        w.int(value);
    }
    Ok(w)
}
