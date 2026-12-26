//! Two-owner reservations, private inventory receipts and the database handoff.

use super::{exchange::state_notice, *};
use crate::{
    profiles::trade::{self, Transfer},
    udp::auth::Work,
};
use protocol::{
    character::Clothing,
    equipment::{Actor, Container, Group, Packet},
};
use tokio::sync::oneshot;

/// Complete proposal submitted to the single database owner.
pub(in crate::udp) struct Job {
    /// Active world generation.
    reset: i32,
    /// Both immutable snapshots, shared with the tick until the result.
    pair: Arc<[Transfer; 2]>,
    /// One completion for the whole exchange.
    reply: oneshot::Sender<bool>,
}

/// Executes an accepted exchange on the worker thread.
impl Job {
    /// Writes the paired changes on `db` and reports a single transaction outcome.
    pub(in crate::udp) fn run(self, db: &mut rusqlite::Connection) {
        let [first, second] = self.pair.as_ref();
        let result = trade::commit(db, self.reset, &self.pair);
        if let Err(error) = &result {
            tracing::error!(%error,reset_id=self.reset,first_player_id=first.player.0,
                second_player_id=second.player.0,"trade failed");
        }
        if self.reply.send(result.is_ok()).is_err() {
            tracing::error!(
                first_player_id = first.player.0,
                second_player_id = second.player.0,
                committed = result.is_ok(),
                "trade result receiver closed"
            );
        }
    }
}

/// A generation-specific batch with outbox capacity reserved before either write.
struct Receipts {
    /// Current tick identity for this mailbox.
    session: SessionId,
    /// On success every permit publishes its own prepared message.
    updates: Vec<(mpsc::OwnedPermit<Notice>, Notice)>,
    /// On failure only the first permit is used to close the window.
    refused: Notice,
}

/// Prepares the two possible outcomes without publishing speculative state.
impl Receipts {
    /// Reserves private replies for `session` on `actor`'s outbox.
    ///
    /// Removes `outgoing` before inserting `incoming`. Only `peer`'s counterpart
    /// that did not initiate settlement receives the `finalized` notification.
    ///
    /// # Errors
    ///
    /// Rejects an unrepresentable inventory update or exhausted mailbox capacity.
    fn reserve(
        session: SessionId,
        actor: &Presence,
        peer: OnlineId,
        outgoing: &[Clothing],
        incoming: &[Clothing],
        finalized: bool,
    ) -> Result<Self, Error> {
        let target = Container::Inventory(Actor::Online(actor.id));
        let mut updates =
            Vec::with_capacity(outgoing.len() + incoming.len() + usize::from(finalized));
        let mut reserve = |notice| {
            let permit = actor
                .mailbox
                .tx
                .clone()
                .try_reserve_owned()
                .map_err(|_| Error::Length)?;
            updates.push((permit, notice));
            Ok::<_, Error>(())
        };
        let inventory = |packet: Packet<'_>| -> Result<Notice, Error> {
            Ok(Notice {
                body: packet.encode().map_err(|_| Error::Field)?.into(),
                mode: Mode::Ordered(Channel(1)),
                subject: None,
            })
        };
        for item in outgoing {
            reserve(inventory(Packet::Remove {
                target,
                item: item.id(),
            })?)?;
        }
        for item in incoming {
            reserve(inventory(Packet::Add {
                target,
                groups: vec![Group {
                    item: item.item(),
                    second: None,
                }],
            })?)?;
        }
        if finalized {
            reserve(state_notice(peer, actor.id, 3)?)?;
        }
        Ok(Self {
            session,
            updates,
            refused: state_notice(peer, actor.id, 0)?,
        })
    }

    /// Publishes the success batch if `committed`, otherwise only a window closure.
    fn send(self, committed: bool) {
        if committed {
            for (permit, notice) in self.updates {
                permit.send(notice);
            }
        } else if let Some((permit, _)) = self.updates.into_iter().next() {
            permit.send(self.refused);
        }
    }
}

/// An authorized exchange holds both inventories until one terminal result.
pub(in crate::udp) struct Settlement {
    /// Policy decision already dispatched by the finalizing participant.
    event: Event,
    /// Tick and database share the same validated replacements.
    pair: Arc<[Transfer; 2]>,
    /// Private reservations in the same order as the owners.
    receipts: [Receipts; 2],
    /// Present only once the writer accepted this exchange.
    result: Option<oneshot::Receiver<bool>>,
}

/// Coordinates generation checks, nonblocking submission and one outcome.
impl Hub {
    /// Stages a doubly sealed exchange initiated by `from` with `peer`.
    ///
    /// # Errors
    ///
    /// Rejects invalid membership, inventories, capacity or reply preparation
    /// before the first mutation. A veto consumes the pair with two private refusals.
    pub(super) fn finalize_trade(&mut self, from: SessionId, peer: SessionId) -> Result<(), Error> {
        let [Some(a), Some(b)] = self.members.get_disjoint_mut([&from, &peer]) else {
            return Err(Error::Index);
        };
        let (Some(left), Some(right)) = (&a.mailbox.deal, &b.mailbox.deal) else {
            return Err(Error::Index);
        };
        let owners = [
            a.inventory.as_ref().ok_or(Error::Field)?,
            b.inventory.as_ref().ok_or(Error::Field)?,
        ];
        let pair = Arc::new(Transfer::pair(owners, [&left.items, &right.items])?);
        let receipts = [
            Receipts::reserve(from, a, b.id, &left.items, &right.items, false)?,
            Receipts::reserve(peer, b, a.id, &right.items, &left.items, true)?,
        ];
        let event = Event {
            session: from,
            action: Action::TradeFinalize(peer),
        };
        let accepted = self.events.permits(event, Edit::None);
        a.mailbox.deal = None;
        b.mailbox.deal = None;
        if !accepted {
            for receipt in receipts {
                receipt.send(false);
            }
            let [first, second] = pair.as_ref();
            tracing::info!(
                first_player_id = first.player.0,
                second_player_id = second.player.0,
                reason = "policy",
                "trade cancelled"
            );
            return Ok(());
        }
        self.items.settlements.extend([from, peer]);
        self.trades.push(Settlement {
            event,
            pair,
            receipts,
            result: None,
        });
        Ok(())
    }

    /// Releases the reservations in `pending`, publishing inventories only if `committed`.
    fn finish_trade(&mut self, pending: Settlement, committed: bool) {
        for (receipt, change) in pending.receipts.into_iter().zip(pending.pair.iter()) {
            self.items.settlements.remove(&receipt.session);
            if let Some(actor) = self.members.get_mut(&receipt.session)
                && let Some((owner, inventory)) = &mut actor.inventory
                && *owner == change.player
            {
                if committed {
                    *inventory = change.next.clone();
                }
                receipt.send(committed);
            }
        }
        self.events.emit(if committed {
            Outcome::Applied(pending.event)
        } else {
            Outcome::Rejected(pending.event)
        });
    }

    /// Submits validated exchanges to `jobs` for `reset` and polls prior writes without waiting.
    pub(in crate::udp) fn settle_trades(&mut self, jobs: &mpsc::Sender<Work>, reset: i32) {
        let mut i = 0;
        while let Some(pending) = self.trades.get(i) {
            let [a, b] = &pending.receipts;
            let nearby = pending.result.is_some() || self.near_trade(a.session, b.session);
            let Some(pending) = self.trades.get_mut(i) else {
                break;
            };
            let [first, second] = pending.pair.as_ref();
            let committed = if let Some(rx) = &mut pending.result {
                match rx.try_recv() {
                    Ok(status) => status,
                    Err(oneshot::error::TryRecvError::Empty) => {
                        i += 1;
                        continue;
                    }
                    Err(oneshot::error::TryRecvError::Closed) => {
                        tracing::error!(
                            first_player_id = first.player.0,
                            second_player_id = second.player.0,
                            "lost trade transaction result"
                        );
                        false
                    }
                }
            } else if !nearby {
                tracing::info!(
                    first_player_id = first.player.0,
                    second_player_id = second.player.0,
                    reason = "participants_unavailable",
                    "trade cancelled"
                );
                false
            } else {
                match jobs.try_reserve() {
                    Ok(permit) => {
                        let (reply, rx) = oneshot::channel();
                        pending.result = Some(rx);
                        permit.send(Work::Trade(Job {
                            reset,
                            pair: pending.pair.clone(),
                            reply,
                        }));
                        i += 1;
                        continue;
                    }
                    Err(mpsc::error::TrySendError::Full(_)) => {
                        i += 1;
                        continue;
                    }
                    Err(mpsc::error::TrySendError::Closed(_)) => {
                        tracing::error!(
                            first_player_id = first.player.0,
                            second_player_id = second.player.0,
                            "trade database worker unavailable"
                        );
                        false
                    }
                }
            };
            let done = self.trades.swap_remove(i);
            self.finish_trade(done, committed);
        }
    }

    /// Drains submitted transactions on shutdown and rejects unsubmitted exchanges.
    pub(in crate::udp) async fn drain_trades(&mut self) {
        while let Some(mut pending) = self.trades.pop() {
            let [first, second] = pending.pair.as_ref();
            let committed = if let Some(rx) = pending.result.take() {
                rx.await.unwrap_or_else(|error|{
                    tracing::error!(%error,first_player_id=first.player.0,second_player_id=second.player.0,
                        "lost trade result at shutdown");
                    false
                })
            } else {
                tracing::info!(
                    first_player_id = first.player.0,
                    second_player_id = second.player.0,
                    reason = "shutdown",
                    "trade cancelled"
                );
                false
            };
            self.finish_trade(pending, committed);
        }
    }
}
