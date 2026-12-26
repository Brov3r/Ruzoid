//! Owner and member transitions over an immutable, committed faction snapshot.

use super::*;
use protocol::reference::{self, Direction, Value};

/// Prepares name reservations and adjusts directory positions on the tick.
impl Directory {
    /// Returns a replacement for `old` with a validated and unique `title`.
    ///
    /// # Errors
    ///
    /// Rejects unchanged, invalid, reserved or oversized titles and snapshots.
    fn renamed(&self, old: &Group, title: &str) -> Result<(Group, Revision), Error> {
        if title == old.title.as_ref() || title.len() > 60 {
            return Err(Error::Field);
        }
        let mut next = Group::new(old.owner, &old.username, title)?;
        if (next.key != old.key && self.names.contains(&next.key))
            || self.pending.iter().any(|p| p.group.key == next.key)
        {
            return Err(Error::Field);
        }
        next.members.clone_from(&old.members);
        next.tag.clone_from(&old.tag);
        next.refresh()?;
        let notice = reference::encode(
            250,
            Direction::Server,
            &[Value::Utf(&old.title), Value::Utf(title)],
        )
        .map_err(|_| Error::Field)?;
        Ok((next, Revision::Rename(notice.into())))
    }

    /// Releases the `retired` snapshot at `index` and shifts all later replay and write positions.
    fn retire(&mut self, index: usize, retired: &Arc<Group>) {
        self.groups.retain(|entry| !Arc::ptr_eq(entry, retired));
        self.names.remove(&retired.key);
        self.accounts.remove(&retired.owner);
        for (member, _) in &retired.members {
            self.accounts.remove(member);
        }
        self.channels.remove(&retired.owner);
        for next in self.cursors.values_mut() {
            if *next > index {
                *next -= 1;
            }
        }
        for proposal in &mut self.pending {
            let position = match &mut proposal.change {
                Change::Create => continue,
                Change::Tag(i)
                | Change::Member { index: i, .. }
                | Change::Revise { index: i, .. } => i,
            };
            if *position > index {
                *position -= 1;
            }
        }
    }
}

/// Validates the acting account before exposing any proposal to policy handlers.
impl Hub {
    /// Resolves `body` for the authenticated sender `from` on the tick.
    ///
    /// # Errors
    ///
    /// Rejects malformed requests, unrelated accounts, missing groups, stale
    /// generations, conflicts and invalid policy replacements.
    pub(in crate::udp::replication::services) fn revise_faction(
        &mut self,
        from: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        if let ([0x86, 0, 254, ..], [Value::I16(0), Value::Bool(show), Value::Bool(pvp)]) =
            (body, fields.as_slice())
        {
            return self.faction_preferences(from, *show, *pvp);
        }
        let [Value::Utf(title), args @ ..] = fields.as_slice() else {
            return Err(Error::Message);
        };
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        let account = actor.inventory.as_ref().ok_or(Error::Index)?.0;
        let (index, group) = self.factions.current(title)?;
        if self
            .factions
            .cursors
            .get(&from)
            .is_some_and(|next| *next <= index)
        {
            return Err(Error::Index);
        }
        let owner = account == group.owner && actor.username == group.username;
        let previous = self.factions.groups.get(index).ok_or(Error::Index)?.clone();
        let (action, mut candidate, mut update) = match (body, args) {
            ([0x86, 0, id @ (247 | 248), ..], [Value::Utf(name)]) => {
                let (target, username) = group
                    .members
                    .iter()
                    .find(|(_, member)| member.as_ref() == *name)
                    .ok_or(Error::Index)?;
                let mut next = group.clone();
                next.members.retain(|(member, _)| member != target);
                let action = if *id == 247
                    && (owner || (account == *target && actor.username == *username))
                {
                    Action::FactionRemoveMember(*target)
                } else if *id == 248 && owner {
                    let receiver = self
                        .members
                        .iter()
                        .find_map(|(&session, other)| {
                            (other.inventory.as_ref()?.0 == *target && other.username == *username)
                                .then_some(session)
                        })
                        .ok_or(Error::Index)?;
                    next.owner = *target;
                    next.username.clone_from(username);
                    next.add(group.owner, &group.username)?;
                    Action::FactionChangeOwner(receiver)
                } else {
                    return Err(Error::Index);
                };
                next.refresh()?;
                (action, next, Revision::Roster)
            }
            ([0x86, 0, 250, ..], [Value::Utf(title)]) if owner => {
                let (next, change) = self.factions.renamed(group, title)?;
                (Action::FactionChangeTitle, next, change)
            }
            ([0x86, 0, 251, ..], []) if owner => {
                let notice = reference::encode(251, Direction::Server, &[Value::Utf(title)])
                    .map_err(|_| Error::Field)?;
                (
                    Action::FactionDisband,
                    group.clone(),
                    Revision::Disband(notice.into()),
                )
            }
            _ => return Err(Error::Field),
        };
        let event = Event {
            session: from,
            action,
        };
        if action == Action::FactionChangeTitle {
            let mut edited = candidate.title.to_string();
            if !self.events.permits(event, Edit::Text(&mut edited)) {
                return Ok(());
            }
            if edited != candidate.title.as_ref() {
                (candidate, update) = self
                    .factions
                    .renamed(group, &edited)
                    .inspect_err(|_| self.events.emit(Outcome::Rejected(event)))?;
            }
        } else if !self.events.permits(event, Edit::None) {
            return Ok(());
        }
        self.factions.pending.push(Pending {
            event,
            group: Arc::new(candidate),
            change: Change::Revise {
                index,
                previous,
                update,
            },
            result: None,
        });
        Ok(())
    }

    /// Relays `show_tag` and `pvp` from a committed member `from` to other visible peers.
    ///
    /// # Errors
    ///
    /// Rejects stale sessions, missing grants or an invalid assigned online ID.
    fn faction_preferences(
        &mut self,
        from: SessionId,
        show_tag: bool,
        pvp: bool,
    ) -> Result<(), Error> {
        let sender = self.members.get_mut(&from).ok_or(Error::Index)?;
        if sender.mailbox.faction.is_none()
            || !self
                .factions
                .accounts
                .contains(&sender.inventory.as_ref().ok_or(Error::Index)?.0)
        {
            return Err(Error::Index);
        }
        let pair = Some([show_tag, pvp]);
        if sender.mailbox.faction_settings == pair {
            return Ok(());
        }
        let id = sender.id;
        let packet: Body = reference::encode(
            254,
            Direction::Server,
            &[Value::I16(id.0), Value::Bool(show_tag), Value::Bool(pvp)],
        )
        .map_err(|_| Error::Field)?
        .into();
        let event = Event {
            session: from,
            action: Action::FactionStats { show_tag, pvp },
        };
        if self.events.permits(event, Edit::None) {
            sender.mailbox.faction_settings = pair;
            sender.intro = None;
            for (&session, observer) in &self.members {
                if session != from {
                    observer
                        .mailbox
                        .send(packet.clone(), Mode::Reliable, Some((id, from)));
                }
            }
            self.events.emit(Outcome::Applied(event));
        }
        Ok(())
    }

    /// Publishes a committed `update` and completes `event` for `previous` at `index`.
    ///
    /// Subscribers still catching up receive `next` through their normal cursor.
    /// Access revocation always precedes any subsequent chat dispatch.
    pub(super) fn install_revision(
        &mut self,
        event: Event,
        index: usize,
        previous: &Arc<Group>,
        next: &Arc<Group>,
        update: &Revision,
    ) {
        let directory = &mut self.factions;
        if !directory
            .groups
            .get(index)
            .is_some_and(|old| Arc::ptr_eq(old, previous))
        {
            tracing::error!(
                player_id = previous.owner.0,
                "committed faction revision lost its reservation"
            );
            self.events.emit(Outcome::Rejected(event));
            return;
        }
        let channel = directory.channels.get(&previous.owner).copied();
        let disband = matches!(update, Revision::Disband(_));
        if !matches!(event.action, Action::FactionRemoveMember(_)) {
            directory.offers.retain(|&(host, _)| host != event.session);
        }
        if !disband {
            if let Action::FactionRemoveMember(departing) = event.action {
                directory.accounts.remove(&departing);
            }
            if previous.owner != next.owner
                && let Some(chat) = directory.channels.remove(&previous.owner)
            {
                directory.channels.insert(next.owner, chat);
            }
            if previous.key != next.key {
                directory.names.remove(&previous.key);
                directory.names.insert(next.key.clone());
            }
            if let Some(slot) = directory.groups.get_mut(index) {
                *slot = next.clone();
            }
        }
        for (&session, actor) in &mut self.members {
            let mailbox = &mut actor.mailbox;
            let lost = channel.is_some()
                && mailbox.faction == channel
                && (disband
                    || actor
                        .inventory
                        .as_ref()
                        .is_none_or(|(id, _)| !next.contains(*id)));
            let leave = if lost {
                mailbox.faction_settings = None;
                actor.intro = None;
                mailbox.faction.take()
            } else {
                None
            };
            // Check the original cursor before disband compacts the directory.
            let unseen = directory
                .cursors
                .get(&session)
                .is_some_and(|cursor| *cursor <= index);
            if unseen && leave.is_none() {
                continue;
            }
            let notice = match update {
                Revision::Roster => &next.snapshot,
                Revision::Rename(body) | Revision::Disband(body) => body,
            };
            if mailbox.tx.capacity() < 1 + usize::from(lost) {
                tracing::debug!(
                    client_id = session.0,
                    "faction revision needs subscriber refresh"
                );
                actor.changes = None;
                continue;
            }
            mailbox.send(notice.clone(), Mode::Reliable, None);
            if let Some(chat) = leave
                && let Err(error) = mailbox.leave_chat(chat, Kind::Faction)
            {
                tracing::debug!(%error, client_id=session.0, "faction departure needs subscriber refresh");
                actor.changes = None;
            }
        }
        if disband {
            directory.retire(index, previous);
        }
        self.events.emit(Outcome::Applied(event));
    }
}
