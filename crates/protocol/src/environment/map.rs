//! The server grid and compact or detailed world-map markers.
use super::{Error, check, fields, finish, flag, horizontal, online};
use crate::{connected::OnlineId, login::take, world::Writer};

/// Primary player's 13- or 15-chunk map window with no corrupt chunks.
///
/// # Examples
///
/// ```
/// use protocol::environment::{Error, ServerMap};
/// let grid = ServerMap { center: [1200, 3400], loaded: [false; 9] };
/// assert_eq!(ServerMap::decode(&grid.encode()?)?, grid);
/// assert_eq!(ServerMap::decode_with_width(&grid.encode_with_width(15)?)?, (grid, 15));
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ServerMap {
    /// World X and Y in whole tiles.
    pub center: [i32; 2],
    /// Nine loading flags in row order, with X changing fastest.
    pub loaded: [bool; 9],
}

/// The server's game ID 39 loading status.
impl ServerMap {
    /// Reads the primary player's loading status from `body`. See [`ServerMap`].
    ///
    /// # Errors
    ///
    /// Rejects other envelopes, slots or widths, malformed or excessive
    /// fields, invalid coordinates or flags, and nonzero corruption counts.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        Self::decode_with_width(body).map(|(grid, _)| grid)
    }

    /// Reads the grid and its width in chunks from `body`. See [`ServerMap`].
    ///
    /// # Errors
    ///
    /// Rejects widths other than 13 and 15 and invalid fields as in [`Self::decode`].
    pub fn decode_with_width(body: &[u8]) -> Result<(Self, u8), Error> {
        let mut input = fields(body, 39)?;
        check(input.bytes(1)? == [0])?;
        let center = [input.int()?, input.int()?];
        check(center.into_iter().all(|n| (0..65536).contains(&n)))?;
        let [width] = take(&mut input.0)?;
        check(matches!(width, 13 | 15))?;
        let mut loaded = [false; 9];
        for cell in &mut loaded {
            *cell = flag(&mut input)?;
        }
        check(input.int()? == 0)?;
        finish(input)?;
        Ok((Self { center, loaded }, width))
    }

    /// Builds the original 13-chunk envelope with nine cell flags. See [`ServerMap`].
    ///
    /// # Errors
    ///
    /// Rejects out-of-world center coordinates.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        self.encode_with_width(13)
    }

    /// Builds a nine-cell envelope for the negotiated `width` in chunks. See [`ServerMap`].
    ///
    /// # Errors
    ///
    /// Rejects widths other than 13 and 15 or out-of-world center coordinates.
    pub fn encode_with_width(self, width: u8) -> Result<Vec<u8>, Error> {
        check(matches!(width, 13 | 15))?;
        let mut out = Writer(vec![0x86, 0, 39, 0]);
        for n in self.center {
            check((0..65536).contains(&n))?;
            out.int(n);
        }
        out.0.push(width);
        out.0.extend(self.loaded.map(u8::from));
        out.int(0);
        Ok(out.0)
    }
}

/// A lookup request for a single world-map marker. See [`MapMarker`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MapRequest(
    /// Requested player, subject to visibility checks by the server.
    pub OnlineId,
);

/// Client form of game ID 118.
impl MapRequest {
    /// Looks up the requested identity in `body` without resolving visibility. See [`MapMarker`].
    ///
    /// # Errors
    ///
    /// Rejects the wrong header, multiple or absent targets, invalid IDs and length mismatches.
    pub fn decode(body: &[u8]) -> Result<Self, Error> {
        let mut input = fields(body, 118)?;
        check(input.bytes(2)? == [0, 1])?;
        let player = online(i16::from_be_bytes(take(&mut input.0)?))?;
        finish(input)?;
        Ok(Self(player))
    }

    /// Reads the distinct detail targets in `body` in client order.
    ///
    /// The count is bounded by the maximum number of admitted players.
    ///
    /// # Errors
    ///
    /// Rejects empty, oversized, repeated, invalid or incorrectly sized requests.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, environment::{MapRequest, Error}};
    /// let ids = MapRequest::targets(&[0x86, 0, 118, 0, 2, 0, 4, 0, 8])?;
    /// assert_eq!(ids, [OnlineId(4), OnlineId(8)]);
    /// # Ok::<(), Error>(())
    /// ```
    pub fn targets(body: &[u8]) -> Result<Vec<OnlineId>, Error> {
        let mut input = fields(body, 118)?;
        let count = usize::from(u16::from_be_bytes(take(&mut input.0)?));
        check((1..=128).contains(&count) && input.0.len() == count * 2)?;
        let mut targets = Vec::with_capacity(count);
        for _ in 0..count {
            let id = online(i16::from_be_bytes(take(&mut input.0)?))?;
            check(!targets.contains(&id))?;
            targets.push(id);
        }
        Ok(targets)
    }

    /// Encodes the one-player request. See [`MapMarker`].
    ///
    /// # Errors
    ///
    /// Rejects an invalid online ID.
    pub fn encode(self) -> Result<[u8; 7], Error> {
        let [a, b] = online(self.0.0)?.0.to_be_bytes();
        Ok([0x86, 0, 118, 0, 1, a, b])
    }
}

/// Authorized identity fields for a visible marker. See [`MapMarker`].
///
/// Each string borrows the input for `'a`, occupies one through 256 bytes
/// and excludes control characters. Keep these fields out of logs.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct MarkerDetails<'a> {
    /// Player's account name.
    pub username: &'a str,
    /// Character's given name.
    pub forename: &'a str,
    /// Character's family name.
    pub surname: &'a str,
    /// Displayed access level.
    pub access: &'a str,
    /// Nonnegative access power, never a request to change privileges.
    pub power: i32,
}

/// Bound identity fields before writing or returning them.
impl MarkerDetails<'_> {
    /// Checks the four names and access power.
    ///
    /// # Errors
    ///
    /// Rejects blank, oversized or control-bearing strings and negative power.
    fn validate(self) -> Result<(), Error> {
        check(self.power >= 0)?;
        for name in [self.username, self.forename, self.surname, self.access] {
            check(
                name.len() <= 256 && !name.trim().is_empty() && !name.chars().any(char::is_control),
            )?;
        }
        Ok(())
    }
}

/// A compact or detailed single-player marker with no visibility exceptions.
///
/// # Examples
///
/// ```
/// use protocol::{connected::OnlineId, environment::{Error, MapMarker, MapRequest}};
/// let request = MapRequest(OnlineId(4));
/// assert_eq!(MapRequest::decode(&request.encode()?)?, request);
/// let marker = MapMarker { player: request.0, revision: 2, position: [1200.5,3400.25], details: None };
/// let body = marker.encode()?;
/// assert!(MapMarker::decode(&body)? == marker);
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone, Copy, PartialEq)]
pub struct MapMarker<'a> {
    /// Online identity of the visible player.
    pub player: OnlineId,
    /// Nonnegative marker revision.
    pub revision: i16,
    /// Horizontal world coordinates in fractional tiles.
    pub position: [f32; 2],
    /// Names borrowed for `'a` or `None` for compact updates.
    pub details: Option<MarkerDetails<'a>>,
}

/// Server form of game ID 118, borrowing optional strings from `body`.
impl<'a> MapMarker<'a> {
    /// Reads one player from `body`, borrowing its details for `'a`. See [`MapMarker`].
    ///
    /// # Errors
    ///
    /// Rejects the wrong header, inconsistent sizes, invalid fields or UTF-8,
    /// multiple players and unseen visibility exceptions.
    pub fn decode(body: &'a [u8]) -> Result<Self, Error> {
        let mut input = fields(body, 118)?;
        let detailed = flag(&mut input)?;
        check(input.bytes(2)? == [0, 1])?;
        let player = online(i16::from_be_bytes(take(&mut input.0)?))?;
        let revision = i16::from_be_bytes(take(&mut input.0)?);
        check(revision >= 0)?;
        let details = if detailed {
            let item = MarkerDetails {
                username: input.text()?,
                forename: input.text()?,
                surname: input.text()?,
                access: input.text()?,
                power: input.int()?,
            };
            item.validate()?;
            Some(item)
        } else {
            None
        };
        let position = [
            f32::from_be_bytes(take(&mut input.0)?),
            f32::from_be_bytes(take(&mut input.0)?),
        ];
        horizontal(position)?;
        if detailed {
            check(input.bytes(3)? == [0; 3])?;
        }
        finish(input)?;
        Ok(Self {
            player,
            revision,
            position,
            details,
        })
    }

    /// Encodes one visible marker after the caller authorizes disclosure. See [`MapMarker`].
    ///
    /// # Errors
    ///
    /// Rejects invalid identities, revisions, names, access power and coordinates.
    pub fn encode(self) -> Result<Vec<u8>, Error> {
        Self::batch(&[self])
    }

    /// Encodes `markers` as one compact or detailed server list.
    ///
    /// # Errors
    ///
    /// Rejects mixed forms, duplicated identities, invalid marker fields or
    /// lists outside the supported one through 128 player range.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{connected::OnlineId, environment::{Error, MapMarker}};
    /// let point = MapMarker { player: OnlineId(4), revision: 1, position: [10.,20.], details: None };
    /// let body = MapMarker::batch(&[point, MapMarker { player: OnlineId(8), ..point }])?;
    /// assert_eq!(body.len(), 30);
    /// # Ok::<(), Error>(())
    /// ```
    pub fn batch(markers: &[Self]) -> Result<Vec<u8>, Error> {
        check((1..=128).contains(&markers.len()))?;
        let detailed = markers.first().ok_or(Error::Length)?.details.is_some();
        let mut out = Writer(vec![0x86, 0, 118, u8::from(detailed)]);
        out.0.extend(
            i16::try_from(markers.len())
                .map_err(|_| Error::Length)?
                .to_be_bytes(),
        );
        let mut seen = [false; 1024];
        for marker in markers {
            let index = usize::try_from(marker.player.0).map_err(|_| Error::Field)?;
            let slot = seen.get_mut(index).ok_or(Error::Field)?;
            check(!*slot && marker.details.is_some() == detailed)?;
            *slot = true;
            marker.write(&mut out)?;
        }
        Ok(out.0)
    }

    /// Appends one authorized record to `out` without a second envelope.
    ///
    /// # Errors
    ///
    /// Rejects invalid fields. Discard partial output on failure.
    fn write(self, out: &mut Writer) -> Result<(), Error> {
        out.0.extend(online(self.player.0)?.0.to_be_bytes());
        check(self.revision >= 0)?;
        out.0.extend(self.revision.to_be_bytes());
        if let Some(item) = self.details {
            item.validate()?;
            for text in [item.username, item.forename, item.surname, item.access] {
                out.utf(text)?;
            }
            out.int(item.power);
        }
        horizontal(self.position)?;
        for coordinate in self.position {
            out.0.extend(coordinate.to_be_bytes());
        }
        if self.details.is_some() {
            out.0.extend([0; 3]);
        }
        Ok(())
    }
}
