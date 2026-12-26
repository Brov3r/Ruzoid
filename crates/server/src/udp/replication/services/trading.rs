//! Generation-bound invitations and sealed offers with durable inventory settlement.

mod exchange;
mod settlement;

use super::*;
use protocol::reference::{self, Direction, Value::I16};
/// Database work and pending tick reservations shared with the owners.
pub(in crate::udp) use settlement::{Job, Settlement};

/// One side of an accepted invitation, valid only while both generations agree.
pub(super) struct Offer {
    /// Session that owns the corresponding reverse reference.
    peer: SessionId,
    /// Original saved records in user-selected order.
    items: Vec<protocol::character::Clothing>,
    /// Agreement to both current lists.
    sealed: bool,
}

/// Constructs a private service message with fixed server-owned `text`.
///
/// # Errors
///
/// Propagates an invalid chat envelope.
fn message(text: &str) -> Result<Notice, Error> {
    Ok(Notice {
        body: social::message(ChatId(5), Kind::Server, "Server", text)?.into(),
        mode: Mode::Reliable,
        subject: None,
    })
}

/// Handles the invitation phase of trading on the simulation tick.
impl Hub {
    /// Validates the primary player control in `body` from generation `from`.
    ///
    /// An invitation occupies both participants for up to thirty seconds.
    /// Only the requester can withdraw it and only its recipient can reply.
    /// A positive reply opens mutually bound offers if storage is available.
    ///
    /// # Errors
    ///
    /// Rejects invalid controls, missing generations, unsolicited replies
    /// and full mailboxes. No queued invitation or refusal is split.
    pub(super) fn trade(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        if self
            .members
            .get(&from)
            .is_some_and(|p| p.mailbox.deal.is_some())
        {
            return self.update_deal(from, body);
        }
        let (control, destination) = match body {
            [0x86, 1, op @ (6 | 7), ..] => {
                let values =
                    reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
                let [I16(0), I16(target)] = values.as_slice() else {
                    return Err(Error::Index);
                };
                (*op, OnlineId(*target))
            }
            _ => match Request::decode(body, |_| None)? {
                Request::Trade { destination } => (5, destination),
                Request::CloseTrade { destination } => (10, destination),
                _ => return Err(Error::Message),
            },
        };
        let sender = self.members.get(&from).ok_or(Error::Index)?;
        let now = Instant::now();
        let peer = self
            .members
            .iter()
            .find_map(|(&key, member)| (key != from && member.id == destination).then_some(key));
        if control == 5 {
            let unavailable = || {
                sender
                    .mailbox
                    .tx
                    .try_send(message("Trade invitation unavailable.")?)
                    .map_err(|_| Error::Index)
            };
            let Some(to) = peer else {
                return unavailable();
            };
            let recipient = self.members.get(&to).ok_or(Error::Index)?;
            if recipient.mailbox.deal.is_some()
                || self.items.has_pending(from)
                || self.items.has_pending(to)
                || !self.index.visible(to, from)
                || !self.index.visible(from, to)
                || sender.position[2].floor() != recipient.position[2].floor()
                || distance(sender, recipient) > 4.0
            {
                return unavailable();
            }
            for (&owner, member) in &self.members {
                if let Some((target, until)) = member.mailbox.trade
                    && until > now
                    && self.members.contains_key(&target)
                {
                    if owner == from && target == to {
                        return Ok(());
                    }
                    if [from, to].contains(&owner) || [from, to].contains(&target) {
                        return unavailable();
                    }
                }
            }
        }
        let to = peer.ok_or(Error::Index)?;
        let open = control == 6 && self.items.trading_ready();
        if open
            && (!self.available(from, to)
                || self
                    .members
                    .get(&to)
                    .is_none_or(|p| p.mailbox.deal.is_some()))
        {
            return Err(Error::Index);
        }
        let [Some(sender), Some(recipient)] = self.members.get_disjoint_mut([&from, &to]) else {
            return Err(Error::Index);
        };
        let (pending, target) = match control {
            5 | 10 => (&mut sender.mailbox.trade, to),
            _ => (&mut recipient.mailbox.trade, from),
        };
        if control != 5 && !pending.is_some_and(|(who, until)| who == target && now < until) {
            return Err(Error::Index);
        }
        let action = match control {
            5 => Action::TradeRequest(to),
            6 => Action::TradeAccept(to),
            7 => Action::TradeReject(to),
            _ => Action::TradeClose(to),
        };
        self.events.run(
            Event {
                session: from,
                action,
            },
            || {
                match control {
                    5..=7 if control != 6 || open => {
                        let id = 256 + u16::from(control);
                        let body = reference::encode(
                            id,
                            Direction::Server,
                            &[I16(sender.id.0), I16(destination.0)],
                        )
                        .map_err(|_| Error::Field)?;
                        recipient
                            .mailbox
                            .tx
                            .try_send(Notice {
                                body: body.into(),
                                mode: Mode::Reliable,
                                subject: Some((sender.id, from)),
                            })
                            .map_err(|_| Error::Index)?;
                    }
                    6 => {
                        let first = sender.mailbox.tx.try_reserve().map_err(|_| Error::Index)?;
                        let second = recipient
                            .mailbox
                            .tx
                            .try_reserve()
                            .map_err(|_| Error::Index)?;
                        let text = "Item exchange is unavailable. No items were transferred.";
                        let [a, b] = [message(text)?, message(text)?];
                        first.send(a);
                        second.send(b);
                    }
                    10 => {}
                    _ => return Err(Error::Message),
                }
                *pending = (control == 5).then_some((to, now + Duration::from_secs(30)));
                if open {
                    sender.mailbox.deal = Some(Offer::new(to));
                    recipient.mailbox.deal = Some(Offer::new(from));
                }
                Ok(())
            },
        )
    }
}
