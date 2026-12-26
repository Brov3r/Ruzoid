//! Authenticated faction offers, pending roster changes and member-only channels.

use super::*;
use protocol::social::{Invitation, Tag};

/// Local cap on additional accounts in one group, independent of online capacity.
const MEMBERS: usize = 128;

/// Changes are prepared on a private candidate until the storage worker commits.
impl Group {
    /// Validates and stages display `text` and packed ABGR `color`.
    ///
    /// # Errors
    ///
    /// Rejects empty, non-alphanumeric or oversized tags.
    pub(super) fn set_tag(&mut self, text: &str, color: u32) -> Result<(), Error> {
        if !(1..=4).contains(&text.encode_utf16().count())
            || !text.chars().all(char::is_alphanumeric)
        {
            return Err(Error::Field);
        }
        self.tag = Some((text.to_owned(), color));
        Ok(())
    }

    /// Adds the authenticated `player` and `username` to the candidate roster.
    ///
    /// # Errors
    ///
    /// Rejects invalid accounts, duplicates, the founder and excessive members.
    pub(super) fn add(&mut self, player: PlayerId, username: &str) -> Result<(), Error> {
        if self.members.len() >= MEMBERS
            || player.0 <= 0
            || self.owner == player
            || self.username.as_ref() == username
            || self
                .members
                .iter()
                .any(|(id, name)| *id == player || name.as_ref() == username)
        {
            return Err(Error::Field);
        }
        self.members.push((player, username.into()));
        Ok(())
    }

    /// Rebuilds the full public roster in persistent joining order.
    ///
    /// # Errors
    ///
    /// Rejects invalid wire strings or an oversized combined snapshot.
    pub(super) fn refresh(&mut self) -> Result<(), Error> {
        let members: Vec<&str> = self.members.iter().map(|(_, name)| name.as_ref()).collect();
        let tag = self.tag.as_ref().map(|(text, color)| Tag {
            text,
            color: *color,
        });
        self.snapshot = social::faction(&self.title, &self.username, &members, tag)?.into();
        Ok(())
    }

    /// Returns whether `player` is the founder or an additional member.
    pub(super) fn contains(&self, player: PlayerId) -> bool {
        self.owner == player || self.members.iter().any(|(id, _)| *id == player)
    }
}

/// Membership and display identity checks include pending reservations.
impl Directory {
    /// Returns whether `player` can still join or found a group.
    pub(super) fn free(&self, player: PlayerId) -> bool {
        !self.accounts.contains(&player) && !self.pending.iter().any(|p| p.group.contains(player))
    }

    /// Resolves an exact `title` without concurrent writes, returning its current index and group.
    ///
    /// # Errors
    ///
    /// Rejects missing or reserved titles and an exhausted write queue.
    pub(super) fn current(&self, title: &str) -> Result<(usize, &Group), Error> {
        if self.pending.len() >= 128
            || self.pending.iter().any(|p| {
                p.group.title.as_ref() == title
                    || matches!(&p.change,
                Change::Revise { previous, .. } if previous.title.as_ref() == title)
            })
        {
            return Err(Error::Field);
        }
        self.groups
            .iter()
            .enumerate()
            .find_map(|(index, g)| (g.title.as_ref() == title).then_some((index, g.as_ref())))
            .ok_or(Error::Index)
    }

    /// Tests case-insensitive uniqueness of `text` outside the group of `owner`.
    fn tag_available(&self, owner: PlayerId, text: &str) -> bool {
        let key = text.to_lowercase();
        self.groups
            .iter()
            .chain(self.pending.iter().map(|p| &p.group))
            .all(|g| {
                g.owner == owner
                    || g.tag
                        .as_ref()
                        .is_none_or(|(other, _)| other.to_lowercase() != key)
            })
    }
}

/// Resolves each live identity on the simulation tick before asking the event manager.
impl Hub {
    /// Handles an invitation, acceptance or tag request in `body` from `from`.
    ///
    /// # Errors
    ///
    /// Rejects malformed requests, unrelated sessions and conflicting operations.
    pub(in crate::udp::replication::services) fn faction_request(
        &mut self,
        from: SessionId,
        body: &[u8],
    ) -> Result<(), Error> {
        let (event, mut candidate, change) = match Request::decode(body, |_| None)? {
            Request::Invite(invitation) => return self.offer(from, invitation),
            Request::Accept(invitation) => {
                let (index, group, host, recipient, account) = self.resolve_offer(invitation)?;
                if recipient != from || !self.factions.offers.contains(&(host, from)) {
                    return Err(Error::Index);
                }
                let mut candidate = group.clone();
                candidate.add(account, invitation.recipient)?;
                (
                    Event {
                        session: from,
                        action: Action::FactionAccept(host),
                    },
                    candidate,
                    Change::Member {
                        index,
                        acceptance: invitation.accept()?.into(),
                    },
                )
            }
            Request::ChangeTag { title, tag } => {
                let actor = self.members.get(&from).ok_or(Error::Index)?;
                let (index, group) = self.factions.current(title)?;
                if actor.inventory.as_ref().map(|(id, _)| *id) != Some(group.owner)
                    || actor.username != group.username
                    || !self.factions.tag_available(group.owner, tag.text)
                    || group
                        .tag
                        .as_ref()
                        .is_some_and(|(text, color)| text == tag.text && *color == tag.color)
                {
                    return Err(Error::Field);
                }
                let mut candidate = group.clone();
                candidate.set_tag(tag.text, tag.color)?;
                (
                    Event {
                        session: from,
                        action: Action::FactionTag,
                    },
                    candidate,
                    Change::Tag(index),
                )
            }
            _ => return Err(Error::Message),
        };
        candidate.refresh()?;
        if self.events.permits(event, Edit::None) {
            self.factions.pending.push(Pending {
                event,
                group: Arc::new(candidate),
                change,
                result: None,
            });
        }
        Ok(())
    }

    /// Resolves `invite` to its group index, group, both generations and recipient account.
    ///
    /// # Errors
    ///
    /// Rejects mismatched names, stale or absent participants, unavailable
    /// groups and already reserved or committed recipient accounts.
    fn resolve_offer(
        &self,
        invite: Invitation<'_>,
    ) -> Result<(usize, &Group, SessionId, SessionId, PlayerId), Error> {
        let (index, group) = self.factions.current(invite.title)?;
        if group.username.as_ref() != invite.host || group.members.len() >= MEMBERS {
            return Err(Error::Index);
        }
        let resolve = |name: &str| {
            self.members
                .iter()
                .find_map(|(id, actor)| {
                    let account = actor.inventory.as_ref()?.0;
                    (actor.username.as_ref() == name).then_some((*id, account))
                })
                .ok_or(Error::Index)
        };
        let (host, owner) = resolve(invite.host)?;
        let (recipient, account) = resolve(invite.recipient)?;
        if owner != group.owner
            || !self.factions.free(account)
            || [host, recipient].iter().any(|id| {
                self.factions
                    .cursors
                    .get(id)
                    .is_some_and(|next| *next <= index)
            })
        {
            return Err(Error::Field);
        }
        Ok((index, group, host, recipient, account))
    }

    /// Sends `invitation` only from the actual founder `from` to its named recipient.
    ///
    /// # Errors
    ///
    /// Rejects invalid identities, duplicate offers and unavailable delivery.
    fn offer(&mut self, from: SessionId, invitation: Invitation<'_>) -> Result<(), Error> {
        let (_, _, host, recipient, _) = self.resolve_offer(invitation)?;
        if host != from || self.factions.offers.contains(&(from, recipient)) {
            return Err(Error::Field);
        }
        let body = invitation.invite()?;
        let target = self.members.get(&recipient).ok_or(Error::Index)?;
        let event = Event {
            session: from,
            action: Action::FactionInvite(recipient),
        };
        self.events.run(event, || {
            let permit = target.mailbox.tx.try_reserve().map_err(|_| Error::Length)?;
            self.factions.offers.insert((from, recipient));
            permit.send(Notice {
                body: body.into(),
                mode: Mode::Reliable,
                subject: None,
            });
            Ok(())
        })
    }

    /// Installs a committed `pending` group revision and notifies current subscribers.
    ///
    /// A client still waiting for the original group receives the latest
    /// complete roster in normal replay.
    pub(super) fn publish_change(&mut self, pending: Pending) {
        let (index, acceptance) = match &pending.change {
            Change::Create => return,
            Change::Tag(index) => (*index, None),
            Change::Member { index, acceptance } => (*index, Some(acceptance)),
            Change::Revise {
                index,
                previous,
                update,
            } => {
                self.install_revision(pending.event, *index, previous, &pending.group, update);
                return;
            }
        };
        let group = pending.group;
        if let Some(slot) = self.factions.groups.get_mut(index) {
            *slot = group.clone();
        } else {
            tracing::error!(
                player_id = group.owner.0,
                "committed faction lost its directory entry"
            );
            self.events.emit(Outcome::Rejected(pending.event));
            return;
        }
        if acceptance.is_some() {
            self.factions
                .accounts
                .extend(group.members.iter().map(|(id, _)| *id));
            self.factions
                .offers
                .retain(|&(_, recipient)| recipient != pending.event.session);
        }
        for (session, actor) in &mut self.members {
            if self
                .factions
                .cursors
                .get(session)
                .is_some_and(|next| *next <= index)
            {
                continue;
            }
            if !publish(
                actor,
                &group,
                &mut self.factions.channels,
                &mut self.next_private,
                acceptance,
            ) {
                tracing::debug!(
                    client_id = session.0,
                    "faction subscriber must refresh after queue saturation"
                );
                actor.changes = None;
            }
        }
        self.events.emit(Outcome::Applied(pending.event));
    }
}

/// Offers the current `group` and optional `acceptance` to `actor` as one batch.
///
/// The first eligible subscriber allocates an ID from `next` in `channels`.
/// Returns false when all required notices cannot be queued together.
pub(super) fn publish(
    actor: &mut Presence,
    group: &Group,
    channels: &mut HashMap<PlayerId, ChatId>,
    next: &mut i32,
    acceptance: Option<&Body>,
) -> bool {
    let mailbox = &mut actor.mailbox;
    let join = mailbox.faction.is_none()
        && actor
            .inventory
            .as_ref()
            .is_some_and(|(id, _)| group.contains(*id));
    let required = 1 + usize::from(acceptance.is_some()) + 2 * usize::from(join);
    if mailbox.tx.capacity() < required {
        return false;
    }
    if join {
        let channel = if let Some(channel) = channels.get(&group.owner) {
            *channel
        } else {
            let channel = ChatId((*next).max(6));
            let Some(after) = channel.0.checked_add(1) else {
                tracing::error!(player_id = group.owner.0, "faction channel space exhausted");
                actor.changes = None;
                return false;
            };
            *next = after;
            channels.insert(group.owner, channel);
            channel
        };
        let Ok(packet) = social::join(channel, Kind::Faction, None) else {
            tracing::error!(
                player_id = group.owner.0,
                "could not encode faction channel"
            );
            actor.changes = None;
            return false;
        };
        mailbox.faction = Some(channel);
        mailbox.send(packet.into(), Mode::Reliable, None);
        mailbox.send(MAIN_TAB.clone(), Mode::Reliable, None);
    }
    mailbox.send(group.snapshot.clone(), Mode::Reliable, None);
    if let Some(body) = acceptance {
        mailbox.send(body.clone(), Mode::Reliable, None);
    }
    true
}
