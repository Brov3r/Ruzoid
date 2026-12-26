//! Strict carton names, scoped to approved views in the current world.

use super::*;
use protocol::objects::CartonName;
use world::furniture::{Address, sprite};

/// Label projection uses the same durable origin as carton contents.
impl Store {
    /// Projects the current label for `key`, if its original box has one.
    ///
    /// # Errors
    ///
    /// Rejects a stored value or address outside the supported wire bounds.
    pub(super) fn carton_label(&self, key: StationKey) -> Result<Option<Body>, Error> {
        if self.carton_labels.is_empty() || key.index != 0 {
            return Ok(None);
        }
        let Some(name) = self
            .binding(key)
            .and_then(|b| self.carton_labels.get(&b.origin))
        else {
            return Ok(None);
        };
        let object = Object {
            square: key.square,
            index: key.object,
        };
        Ok(Some(CartonName { object, name }.encode()?.into()))
    }

    /// Resolves `key` to an unambiguous original box disclosed to `from`.
    ///
    /// # Errors
    ///
    /// Rejects undisclosed or stale views, stacks, unsupported sprites,
    /// moving furniture and pending square replacements.
    fn label_origin(&self, from: SessionId, key: StationKey) -> Result<Address, Error> {
        let station = self.stations.get(&key).ok_or(Error::Index)?;
        let revision = station.binding.ok_or(Error::Index)?;
        if !station.viewers.contains(&from)
            || self.binding(key) != Some(revision)
            || !matches!(sprite(revision.origin), Some(95248..=95251))
            || self.missed.get(&from).is_some_and(|keys|keys.contains_key(&key))
            || self.pending.values().any(|change| matches!(&change.transfer,Some(Transfer::Carton(edit)) if edit.square==key.square))
        {
            return Err(Error::Index);
        }
        Ok(revision.origin)
    }
}

/// Name changes are synchronous on the simulation owner and never load scripts.
impl Hub {
    /// Checks `body` against the live compartment accessed by generation `from`.
    ///
    /// Accepted names follow that origin through moves until world shutdown.
    /// Each eligible viewer receives one rebuilt table behind earlier introductions.
    ///
    /// # Errors
    ///
    /// Rejects invalid labels, missing access, an actor outside reach,
    /// unsupported objects or invalid policy edits without changing state.
    pub(in crate::udp::replication) fn rename_carton(
        &mut self,
        from: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let request = CartonName::decode(body)?;
        let key = StationKey {
            square: request.object.square,
            object: request.object.index,
            index: 0,
        };
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        if actor.inventory.is_none() || !reachable(&self.windows, actor.position, key.square) {
            return Err(Error::Index);
        }
        let origin = self.items.label_origin(from, key)?;
        if self
            .items
            .carton_labels
            .get(&origin)
            .is_some_and(|old| &**old == request.name)
        {
            return Ok(());
        }
        let event = Event {
            session: from,
            action: Action::RenameCarton(key),
        };
        let mut name = request.name.to_owned();
        if !self.events.permits(event, Edit::Text(&mut name)) {
            return Ok(());
        }
        let result = (|| {
            let packet: Body = CartonName {
                object: request.object,
                name: &name,
            }
            .encode()?
            .into();
            let current = self.members.get(&from).ok_or(Error::Index)?;
            if self.items.label_origin(from, key)? != origin
                || !reachable(&self.windows, current.position, key.square)
            {
                return Err(Error::Index);
            }
            let station = self.items.stations.get(&key).ok_or(Error::Index)?;
            let edited = name != request.name;
            self.items
                .carton_labels
                .insert(origin, name.into_boxed_str());
            for &session in &station.viewers {
                if (session != from || edited)
                    && let Some(viewer) = self.members.get_mut(&session)
                    && in_floor_window(viewer, key.square)
                {
                    Store::enqueue(&mut self.items.loading, session, viewer, packet.clone());
                }
            }
            Ok(())
        })();
        self.events.emit(if result.is_ok() {
            Notice::Applied(event)
        } else {
            Notice::Rejected(event)
        });
        result
    }
}
