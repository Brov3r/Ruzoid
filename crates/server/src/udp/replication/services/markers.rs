//! Opt-in faction map positions and authorized detail replies.

use super::*;
use protocol::environment::{MapMarker, MapRequest, MarkerDetails};

/// Projects the same committed grant used by the private faction channel.
impl Hub {
    /// Handles one bounded lookup in `body` for `from` without changing permissions.
    ///
    /// # Errors
    ///
    /// Rejects stale sessions, malformed lists or invalid stored marker fields.
    pub(super) fn marker_request(&self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let target = MapRequest::targets(body).map_err(|_| Error::Field)?;
        let viewer = self.members.get(&from).ok_or(Error::Index)?;
        self.send_markers(viewer, Some(&target))
    }

    /// Sends the latest compact list once per elapsed second when enabled.
    pub(in crate::udp) fn publish_markers(&self) {
        if self.marker_revisions.is_none() {
            return;
        }
        for viewer in self.members.values() {
            if let Err(error) = self.send_markers(viewer, None) {
                tracing::debug!(%error,online_id=viewer.id.0,"could not publish faction markers");
            }
        }
    }

    /// Projects compact markers for `viewer` or full details restricted to `requested` IDs.
    ///
    /// A faction channel is allocated only after membership commits and revoked
    /// on the tick that installs a removal. The common grant also applies outside
    /// the visibility grid. Only confirmed sessions with live inventories qualify.
    ///
    /// # Errors
    ///
    /// Rejects missing revisions, invalid saved names or unencodable positions.
    fn send_markers(&self, viewer: &Presence, requested: Option<&[OnlineId]>) -> Result<(), Error> {
        let (Some(revisions), Some(grant)) = (&self.marker_revisions, viewer.mailbox.faction)
        else {
            return Ok(());
        };
        if viewer.changes.is_none() || viewer.inventory.is_none() {
            return Ok(());
        }
        let mut points = Vec::new();
        for other in self.members.values() {
            if other.id == viewer.id
                || other.mailbox.faction != Some(grant)
                || other.changes.is_none()
                || other.inventory.is_none()
                || requested.is_some_and(|targets| !targets.contains(&other.id))
            {
                continue;
            }
            let details = if requested.is_some() {
                let (forename, surname) = other.appearance.names()?;
                Some(MarkerDetails {
                    username: &other.username,
                    forename,
                    surname,
                    access: "user",
                    power: 0,
                })
            } else {
                None
            };
            let [x, y, _] = other.position;
            points.push(MapMarker {
                player: other.id,
                revision: *revisions.get(&other.id).ok_or(Error::Index)?,
                position: [x, y],
                details,
            });
        }
        if !points.is_empty() {
            points.sort_unstable_by_key(|point| point.player.0);
            let body = MapMarker::batch(&points).map_err(|_| Error::Field)?;
            viewer.mailbox.send(
                body.into(),
                Mode::Sequenced {
                    channel: Channel(0),
                    reliable: false,
                },
                None,
            );
        }
        Ok(())
    }
}
