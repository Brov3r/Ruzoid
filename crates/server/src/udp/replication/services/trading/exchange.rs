//! Peer-bound trading window controls and immutable offer validation.

use super::*;
use protocol::{
    character::Clothing,
    equipment::ItemId,
    reference::Value::{I32, U8},
};

/// Maximum instances on each side, leaving room for all replies in one mailbox.
const LIMIT: usize = 8;

/// Validates one side against the current owner rather than a client-provided record.
impl Offer {
    /// Opens an empty offer bound to `peer`.
    pub(super) fn new(peer: SessionId) -> Self {
        Self {
            peer,
            items: Vec::new(),
            sealed: false,
        }
    }

    /// Checks the entire saved offer against `actor` before any further agreement.
    fn current(&self, actor: &Presence) -> bool {
        self.items.iter().all(|saved| {
            eligible(actor, saved.id()).is_some_and(|item| item.record() == saved.record())
        })
    }
}

/// Resolves `id` in `owner` without exposing equipped items or nested ownership.
fn eligible(owner: &Presence, id: ItemId) -> Option<&Clothing> {
    let (_, inventory) = owner.inventory.as_ref()?;
    let item = inventory.get(id)?;
    (id.0 > 0
        && !inventory.held(id)
        && !inventory.worn(id)
        && !item.is_bag()
        && item.carton_sprite().is_none())
    .then_some(item)
}

/// Builds a channel-zero UI notice from `sender` to `peer` for `state`.
///
/// # Errors
///
/// Rejects invalid online IDs or state ordinals.
pub(super) fn state_notice(sender: OnlineId, peer: OnlineId, state: u8) -> Result<Notice, Error> {
    let body = reference::encode(
        266,
        Direction::Server,
        &[I16(sender.0), I16(peer.0), U8(state)],
    )
    .map_err(|_| Error::Field)?;
    Ok(Notice {
        body: body.into(),
        mode: Mode::Ordered(Channel(0)),
        subject: None,
    })
}

/// Closes both halves held by `a` and `b`, recording the server-owned `reason` once.
///
/// The initiating window already closed when `local_close` is true.
fn close(a: &mut Presence, b: &mut Presence, local_close: bool, reason: &'static str) {
    a.mailbox.deal = None;
    b.mailbox.deal = None;
    if let (Some((first, _)), Some((second, _))) = (&a.inventory, &b.inventory) {
        tracing::info!(
            first_player_id = first.0,
            second_player_id = second.0,
            reason,
            "trade cancelled"
        );
    }
    let ids = [a.id, b.id];
    for (actor, peer) in
        [(b, ids[0]), (a, ids[1])]
            .into_iter()
            .take(if local_close { 1 } else { 2 })
    {
        if let Ok(notice) = state_notice(peer, actor.id, 0) {
            actor.mailbox.send(notice.body, notice.mode, None);
        } else {
            tracing::debug!(online_id = actor.id.0, "could not encode trade closure");
        }
    }
}

/// Validates trading proximity and applies one authenticated UI operation per packet.
impl Hub {
    /// Checks mutual visibility, distance and both connected owners `a` and `b`.
    pub(super) fn near_trade(&self, a: SessionId, b: SessionId) -> bool {
        let (Some(first), Some(second)) = (self.members.get(&a), self.members.get(&b)) else {
            return false;
        };
        a != b
            && first.inventory.is_some()
            && second.inventory.is_some()
            && first.changes.is_some()
            && second.changes.is_some()
            && self.index.visible(a, b)
            && self.index.visible(b, a)
            && first.position[2].floor() == second.position[2].floor()
            && distance(first, second) <= 4.0
    }

    /// Checks `a` and `b` can open or continue their current deal.
    pub(super) fn available(&self, a: SessionId, b: SessionId) -> bool {
        self.near_trade(a, b)
            && [a, b]
                .iter()
                .all(|&id| !self.items.has_pending(id) && !self.windows.timed(id))
    }

    /// Closes a stale pair once after `session` moves or commits an inventory change.
    pub(in crate::udp::replication) fn recheck_trade(&mut self, session: SessionId) {
        let Some(peer) = self
            .members
            .get(&session)
            .and_then(|p| p.mailbox.deal.as_ref())
            .map(|d| d.peer)
        else {
            return;
        };
        let near = self.near_trade(session, peer);
        if session != peer
            && let [Some(a), Some(b)] = self.members.get_disjoint_mut([&session, &peer])
            && let (Some(left), Some(right)) = (&a.mailbox.deal, &b.mailbox.deal)
            && right.peer == session
            && (!near || !left.current(a) || !right.current(b))
        {
            close(a, b, false, "state_changed");
        }
    }

    /// Invalidates invitations and closes an open window when `session` departs.
    pub(in crate::udp::replication) fn depart_trade(&mut self, session: SessionId) {
        for p in self.members.values_mut() {
            if p.mailbox.trade.is_some_and(|(other, _)| other == session) {
                p.mailbox.trade = None;
            }
        }
        let Some(peer) = self
            .members
            .get(&session)
            .and_then(|p| p.mailbox.deal.as_ref())
            .map(|d| d.peer)
        else {
            return;
        };
        if session != peer
            && let [Some(a), Some(b)] = self.members.get_disjoint_mut([&session, &peer])
            && b.mailbox
                .deal
                .as_ref()
                .is_some_and(|other| other.peer == session)
        {
            close(a, b, true, "disconnected");
            let explanation = protocol::objects::Response::Halo {
                player: b.id,
                text: "Trade cancelled. Your partner disconnected.",
                separator: "[br/]",
            };
            match explanation.encode() {
                Ok(body) => b.mailbox.send(body.into(), Mode::Reliable, None),
                Err(error) => {
                    tracing::debug!(online_id = b.id.0, %error, "could not encode trade departure");
                }
            }
        }
    }

    /// Validates `body` against the exact deal owned by `from` and relays accepted edits.
    ///
    /// # Errors
    ///
    /// Rejects stale generations, unsupported slots, spoofed ownership, changed
    /// snapshots, malformed fields or a peer without room for the notification.
    pub(super) fn update_deal(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let id = match body {
            [0x86, 1, op @ 8..=10, ..] => 256 + u16::from(*op),
            _ => return Err(Error::Message),
        };
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let [I16(0), I16(target), value] = fields.as_slice() else {
            return Err(Error::Index);
        };
        let peer = self
            .members
            .get(&from)
            .and_then(|p| p.mailbox.deal.as_ref())
            .ok_or(Error::Index)?
            .peer;
        if peer == from {
            return Err(Error::Index);
        }
        let available = self.available(from, peer);
        let [Some(a), Some(b)] = self.members.get_disjoint_mut([&from, &peer]) else {
            return Err(Error::Index);
        };
        let (Some(left), Some(right)) = (&a.mailbox.deal, &b.mailbox.deal) else {
            return Err(Error::Index);
        };
        if *target != b.id.0 || right.peer != from {
            return Err(Error::Index);
        }
        if matches!((id, value), (266, U8(0))) {
            return self.events.run(
                Event {
                    session: from,
                    action: Action::TradeClose(peer),
                },
                || {
                    close(a, b, true, "window_closed");
                    Ok(())
                },
            );
        }
        if !available || !left.current(a) || !right.current(b) {
            close(a, b, false, "state_changed");
            return Err(Error::Field);
        }
        let mut added = None;
        let (action, body) = match (id, value) {
            (264 | 265, I32(raw)) => {
                let item = ItemId(*raw);
                let add = id == 264;
                if left.items.iter().any(|entry| entry.id() == item) == add {
                    return Ok(());
                }
                let bytes = if add {
                    let Some(owned) = eligible(a, item).filter(|_| left.items.len() < LIMIT) else {
                        close(a, b, false, "invalid_offer");
                        return Err(Error::Field);
                    };
                    added = Some(owned.clone());
                    social::trade_offer(a.id, b.id, owned)?
                } else {
                    reference::encode(
                        265,
                        Direction::Server,
                        &[I16(a.id.0), I16(b.id.0), I32(*raw)],
                    )
                    .map_err(|_| Error::Field)?
                };
                (Action::TradeOffer { peer, item, add }, Body::from(bytes))
            }
            (266, U8(state @ (1 | 2))) => {
                let sealed = *state == 1;
                if left.sealed == sealed {
                    return Ok(());
                }
                (
                    Action::TradeSeal { peer, sealed },
                    state_notice(a.id, b.id, *state)?.body,
                )
            }
            (266, U8(3)) if left.sealed && right.sealed => {
                return self.finalize_trade(from, peer);
            }
            _ => return Err(Error::Field),
        };
        let Ok(permit) = b.mailbox.tx.clone().try_reserve_owned() else {
            close(a, b, false, "outbox_full");
            return Err(Error::Index);
        };
        self.events.run(
            Event {
                session: from,
                action,
            },
            || {
                let (Some(left), Some(right)) = (&mut a.mailbox.deal, &mut b.mailbox.deal) else {
                    return Err(Error::Index);
                };
                match action {
                    Action::TradeSeal { sealed, .. } => left.sealed = sealed,
                    Action::TradeOffer { item, .. } => {
                        if let Some(record) = added {
                            left.items.push(record);
                        } else {
                            left.items.retain(|entry| entry.id() != item);
                        }
                        left.sealed = false;
                        right.sealed = false;
                    }
                    _ => return Err(Error::Message),
                }
                permit.send(Notice {
                    body,
                    mode: Mode::Ordered(Channel(0)),
                    subject: Some((a.id, from)),
                });
                Ok(())
            },
        )
    }
}
