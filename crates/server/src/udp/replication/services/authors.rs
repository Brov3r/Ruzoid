//! Viewer-private map author filters owned by the simulation tick.

use super::*;
use crate::{profiles::authors as storage, udp::auth::Work};
use std::collections::HashSet;
use tokio::sync::oneshot;
use world::simulation::PlayerId;

/// A checked change and the private correction for an optimistic local edit.
struct Change {
    /// Immutable policy identity, including both generations and the requested flag.
    event: Event,
    /// Stable account to add or remove.
    account: PlayerId,
    /// Previous membership, sent only on failure to the original viewer.
    correction: Body,
}

/// Terminal worker result, distinct from an in-flight or queued operation.
enum Receipt {
    /// Complete initial snapshot in stable account order.
    Loaded(
        /// Checked names for the private restoration messages.
        Vec<(PlayerId, String)>,
    ),
    /// A single row was inserted or removed.
    Saved,
    /// No change was confirmed.
    Failed,
}

/// A single outstanding read or update for one viewer generation.
struct Pending {
    /// Viewer generation that may receive an answer.
    session: SessionId,
    /// Durable owner of the list.
    viewer: PlayerId,
    /// Absent for the initial read.
    change: Option<Change>,
    /// Present after the worker accepted the operation.
    result: Option<oneshot::Receiver<Receipt>>,
}

/// World owner cache and bounded queue for currently admitted viewers.
#[derive(Default)]
pub(in crate::udp) struct Directory {
    /// Only successful loads enable subsequent edits.
    hidden: HashMap<SessionId, HashSet<PlayerId>>,
    /// At most one operation per generation, retained across submitted writes.
    pending: Vec<Pending>,
}

/// Maps an active `actor` to its authenticated account.
fn account(actor: &Presence) -> Option<PlayerId> {
    actor.changes.as_ref()?;
    actor.inventory.as_ref().map(|(owner, _)| *owner)
}

/// Controls the lifetime of generation-specific visibility.
impl Directory {
    /// Schedules a private read for `session` when `actor` is fully admitted.
    pub(in crate::udp::replication) fn subscribe(&mut self, session: SessionId, actor: &Presence) {
        if let Some(viewer) = account(actor) {
            self.pending.push(Pending {
                session,
                viewer,
                change: None,
                result: None,
            });
        }
    }

    /// Releases the cache for `session`, leaving accepted writes to finish once.
    pub(in crate::udp::replication) fn depart(&mut self, session: SessionId) {
        self.hidden.remove(&session);
    }
}

/// A single private SQLite operation, independent of network data.
pub(in crate::udp) struct Job {
    /// Current reset for the map.
    reset: i32,
    /// Authenticated viewer.
    viewer: PlayerId,
    /// Author account and requested flag, absent for an initial read.
    change: Option<(PlayerId, bool)>,
    /// Sole reply to the simulation owner.
    reply: oneshot::Sender<Receipt>,
}

/// Runs only on the dedicated database thread.
impl Job {
    /// Loads or updates one viewer on `db` and sends a terminal response.
    pub(in crate::udp) fn run(self, db: &rusqlite::Connection) {
        let result = match self.change {
            Some((author, hidden)) => {
                storage::set(db, self.reset, self.viewer, author, hidden).map(|()| Receipt::Saved)
            }
            None => storage::load(db, self.reset, self.viewer).map(Receipt::Loaded),
        };
        let outcome = result.unwrap_or_else(|error| {
            tracing::error!(%error, reset_id=self.reset, player_id=self.viewer.0,
                writing=self.change.is_some(), "map author preference storage failed");
            Receipt::Failed
        });
        if self.reply.send(outcome).is_err() {
            tracing::error!(
                player_id = self.viewer.0,
                "map author result receiver closed"
            );
        }
    }
}

/// Encodes one ordered author batch with flag `hidden` and the given `names`.
///
/// # Errors
///
/// Rejects empty or oversized messages and invalid text lengths.
fn batch(hidden: bool, names: &[(PlayerId, String)]) -> Result<Body, Error> {
    if names.is_empty() {
        return Err(Error::Length);
    }
    let count = i8::try_from(names.len()).map_err(|_| Error::Length)?;
    let mut fields = Vec::with_capacity(names.len() + 2);
    fields.extend([Value::Bool(hidden), Value::I8(count)]);
    fields.extend(names.iter().map(|(_, name)| Value::Utf(name)));
    reference::encode(38, Direction::Server, &fields)
        .map(Into::into)
        .map_err(|_| Error::Field)
}

/// Installs a complete `snapshot` for `actor`, returning the committed account set.
///
/// # Errors
///
/// Rejects an unencodable or undeliverable snapshot before enabling edits.
fn restore(actor: &Presence, snapshot: &[(PlayerId, String)]) -> Result<HashSet<PlayerId>, Error> {
    let messages = snapshot
        .chunks(127)
        .map(|page| batch(true, page).map(|body| (0, body)))
        .collect::<Result<Vec<_>, _>>()?;
    if !actor.mailbox.treatment(messages) {
        return Err(Error::Length);
    }
    Ok(snapshot.iter().map(|(author, _)| *author).collect())
}

/// Coordinates the client's immediate local edit and the durable private set.
impl Hub {
    /// Stages one exact map author preference from authenticated `from` in `body`.
    ///
    /// # Errors
    ///
    /// Rejects unsupported batches, stale membership, missing authority, overlapping
    /// edits and unavailable private corrections before writing to the database.
    pub(super) fn author_visibility(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        if body.len() > 135 {
            return Err(Error::Length);
        }
        let fields = reference::decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let [Value::Bool(hidden), Value::I8(1), Value::Utf(name)] = fields.as_slice() else {
            return Err(Error::Field);
        };
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        let viewer = account(actor).ok_or(Error::Index)?;
        let (author, target) = self
            .members
            .iter()
            .find(|(_, member)| member.username.as_ref() == *name)
            .ok_or(Error::Index)?;
        let id = account(target).ok_or(Error::Index)?;
        let directory = self.authors.as_mut().ok_or(Error::Index)?;
        let current = directory.hidden.get(&from).ok_or(Error::Index)?;
        if directory.pending.iter().any(|entry| entry.session == from) {
            return Err(Error::Index);
        }
        if current.contains(&id) == *hidden {
            return Ok(());
        }
        let correction = batch(!*hidden, &[(id, target.username.to_string())])?;
        let event = Event {
            session: from,
            action: Action::AuthorVisibility {
                author: *author,
                hidden: *hidden,
            },
        };
        if (*hidden && current.len() >= storage::LIMIT) || !self.events.permits(event, Edit::None) {
            return actor
                .mailbox
                .inventory(correction, 0)
                .then_some(())
                .ok_or(Error::Length);
        }
        directory.pending.push(Pending {
            session: from,
            viewer,
            change: Some(Change {
                event,
                account: id,
                correction,
            }),
            result: None,
        });
        Ok(())
    }

    /// Applies `receipt` to the exact viewer of `pending` and publishes one write outcome.
    fn finish_authors(&mut self, pending: Pending, receipt: Receipt) {
        let Pending {
            session,
            viewer,
            change,
            ..
        } = pending;
        let actor = self
            .members
            .get_mut(&session)
            .filter(|actor| account(actor) == Some(viewer));
        if let Some(change) = change {
            let committed = matches!(receipt, Receipt::Saved);
            if let Some(actor) = actor {
                if committed {
                    if let Some(cache) = self
                        .authors
                        .as_mut()
                        .and_then(|directory| directory.hidden.get_mut(&session))
                        && let Action::AuthorVisibility { hidden, .. } = change.event.action
                    {
                        if hidden {
                            cache.insert(change.account);
                        } else {
                            cache.remove(&change.account);
                        }
                    }
                } else if !actor.mailbox.inventory(change.correction, 0) {
                    actor.changes = None;
                }
            }
            self.events.emit(if committed {
                Outcome::Applied(change.event)
            } else {
                Outcome::Rejected(change.event)
            });
        } else if let (Some(actor), Receipt::Loaded(snapshot), Some(directory)) =
            (actor, receipt, &mut self.authors)
        {
            match restore(actor, &snapshot) {
                Ok(cache) => {
                    directory.hidden.insert(session, cache);
                }
                Err(error) => {
                    tracing::debug!(%error,client_id=session.0, "private map preference replay unavailable");
                    actor.changes = None;
                }
            }
        }
    }

    /// Polls prior work and submits valid viewer operations to `jobs` for `reset`.
    pub(in crate::udp) fn settle_authors(&mut self, jobs: &mpsc::Sender<Work>, reset: i32) {
        let mut i = 0;
        while let Some(directory) = &mut self.authors {
            let Some(pending) = directory.pending.get_mut(i) else {
                break;
            };
            let receipt = if let Some(rx) = &mut pending.result {
                match rx.try_recv() {
                    Ok(receipt) => receipt,
                    Err(oneshot::error::TryRecvError::Empty) => {
                        i += 1;
                        continue;
                    }
                    Err(oneshot::error::TryRecvError::Closed) => {
                        tracing::error!(player_id = pending.viewer.0, "map preference result lost");
                        Receipt::Failed
                    }
                }
            } else {
                let viewer = pending.viewer;
                let change = pending.change.as_ref().and_then(|change| {
                    let Action::AuthorVisibility { author, hidden } = change.event.action else {
                        return None;
                    };
                    (account(self.members.get(&author)?) == Some(change.account))
                        .then_some((change.account, hidden))
                });
                if self.members.get(&pending.session).and_then(account) != Some(viewer)
                    || pending.change.is_some() != change.is_some()
                {
                    Receipt::Failed
                } else {
                    match jobs.try_reserve() {
                        Ok(permit) => {
                            let (reply, rx) = oneshot::channel();
                            pending.result = Some(rx);
                            permit.send(Work::Authors(Job {
                                reset,
                                viewer,
                                change,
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
                            tracing::error!(player_id = viewer.0, "map preference worker closed");
                            Receipt::Failed
                        }
                    }
                }
            };
            let pending = directory.pending.swap_remove(i);
            self.finish_authors(pending, receipt);
        }
    }

    /// Waits for accepted writes on shutdown and rejects unsubmitted changes.
    pub(in crate::udp) async fn drain_authors(&mut self) {
        while let Some(mut pending) = self
            .authors
            .as_mut()
            .and_then(|directory| directory.pending.pop())
        {
            let receipt = if let Some(rx) = pending.result.take() {
                rx.await.unwrap_or_else(|error|{
                    tracing::error!(%error,player_id=pending.viewer.0,"map preference shutdown result lost");
                    Receipt::Failed
                })
            } else {
                Receipt::Failed
            };
            self.finish_authors(pending, receipt);
        }
    }
}
