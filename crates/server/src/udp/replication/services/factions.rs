//! Account-bound faction creation and paced publication of committed snapshots.

use super::*;
use crate::{events::EventManager, udp::auth::Work};
use rusqlite::{Connection, params};
use std::collections::HashSet;
use tokio::sync::oneshot;
use world::simulation::PlayerId;

/// Local bound on cached groups per world, including in-flight proposals.
const LIMIT: usize = 4096;

/// A validated founder and a snapshot encoded once for every observer.
struct Group {
    /// Immutable account from the admitted inventory.
    owner: PlayerId,
    /// Authenticated spelling for the conditional database insert.
    username: Box<str>,
    /// Approved display spelling.
    title: Box<str>,
    /// Lowercase uniqueness key.
    key: String,
    /// Public ID 253, without a tag or additional members.
    snapshot: Body,
}

/// Validates both restored and proposed groups.
impl Group {
    /// Builds a group for `owner` using server `username` and proposed `title`.
    ///
    /// # Errors
    ///
    /// Rejects invalid accounts, markup, ambiguous whitespace or invalid wire strings.
    fn new(owner: PlayerId, username: &str, title: &str) -> Result<Self, Error> {
        if owner.0 <= 0
            || title.trim() != title
            || !title
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        {
            return Err(Error::Field);
        }
        let snapshot = social::faction(title, username, &[], None)?.into();
        Ok(Self {
            owner,
            username: username.into(),
            title: title.into(),
            key: title.to_lowercase(),
            snapshot,
        })
    }
}

/// Single atomic write on the SQLite worker.
pub(in crate::udp) struct Job {
    /// Reset to which the founding character belongs.
    reset: i32,
    /// Immutable proposal approved by the tick.
    group: Arc<Group>,
    /// Completion returned only after SQLite has finished.
    reply: oneshot::Sender<bool>,
}

/// Commits an owner and unique name together.
impl Job {
    /// Inserts a group into `db` only if the owner still has this world's primary character.
    pub(in crate::udp) fn run(self, db: &Connection) {
        let g = &self.group;
        let result = db.execute(
            "INSERT INTO factions(reset_id,player_id,title,title_key)
            SELECT ?1,p.id,?3,?4 FROM players p JOIN characters c ON c.player_id=p.id
            WHERE p.id=?2 AND p.username=?5 AND c.reset_id=?1 AND c.slot=0
            ON CONFLICT DO NOTHING",
            params![self.reset, g.owner.0, g.title, g.key, g.username],
        );
        let ok = match result {
            Ok(1) => true,
            Ok(_) => {
                tracing::debug!(
                    player_id = g.owner.0,
                    reset_id = self.reset,
                    "faction owner or title unavailable"
                );
                false
            }
            Err(error) => {
                tracing::error!(player_id=g.owner.0,reset_id=self.reset,%error,"faction write failed");
                false
            }
        };
        if self.reply.send(ok).is_err() {
            tracing::debug!(
                player_id = g.owner.0,
                committed = ok,
                "faction owner loop stopped"
            );
        }
    }
}

/// A reservation held until departure before submission or the durable outcome.
struct Pending {
    /// Original generation and action for the outcome.
    event: Event,
    /// Approved account and name.
    group: Arc<Group>,
    /// Present after handoff to the database owner.
    result: Option<oneshot::Receiver<bool>>,
}

/// Bounded owner and name indexes, with publication cursors only while behind.
#[derive(Default)]
pub(in crate::udp) struct Directory {
    /// Immutable snapshots in append order.
    groups: Vec<Arc<Group>>,
    /// Committed identities, independent of temporary online IDs.
    owners: HashSet<PlayerId>,
    /// Uniqueness keys of committed names.
    names: HashSet<String>,
    /// At most one proposal per founder, bounded by the player limit.
    pending: Vec<Pending>,
    /// Index of the next unsent snapshot per connected generation.
    cursors: HashMap<SessionId, usize>,
}

/// Tracks unique names and identities independently of login order.
impl Directory {
    /// Restores the bounded directory for `reset` on a blocking worker with `db`.
    ///
    /// # Errors
    ///
    /// Fails startup on missing owners, duplicate keys, invalid snapshots or SQL errors.
    pub(in crate::udp) fn load(db: &Connection, reset: i32) -> anyhow::Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS factions(
          reset_id INTEGER NOT NULL,
          player_id INTEGER NOT NULL REFERENCES players(id),
          title TEXT NOT NULL CHECK(length(title) BETWEEN 3 AND 15),
          title_key TEXT NOT NULL,
          PRIMARY KEY(reset_id,player_id), UNIQUE(reset_id,title_key)
        ) STRICT;",
        )?;
        let mut query=db.prepare("SELECT f.player_id,p.username,f.title,f.title_key FROM factions f
          LEFT JOIN players p ON p.id=f.player_id WHERE f.reset_id=?1 ORDER BY f.player_id LIMIT ?2")?;
        let mut rows = query.query(params![reset, i64::try_from(LIMIT + 1)?])?;
        let mut directory = Self::default();
        while let Some(row) = rows.next()? {
            let g = Group::new(
                PlayerId(row.get(0)?),
                &row.get::<_, String>(1)?,
                &row.get::<_, String>(2)?,
            )?;
            anyhow::ensure!(
                g.key == row.get::<_, String>(3)? && directory.available(&g),
                "invalid faction identity or directory limit"
            );
            directory.insert(Arc::new(g));
        }
        Ok(directory)
    }

    /// Returns whether `group` fits without conflicting with committed or reserved entries.
    fn available(&self, group: &Group) -> bool {
        self.groups.len() + self.pending.len() < LIMIT
            && !self.names.contains(&group.key)
            && !self.owners.contains(&group.owner)
            && !self
                .pending
                .iter()
                .any(|p| p.group.owner == group.owner || p.group.key == group.key)
    }

    /// Publishes `group` to the in-memory indexes only after a successful insert.
    fn insert(&mut self, group: Arc<Group>) {
        self.names.insert(group.key.clone());
        self.owners.insert(group.owner);
        self.groups.push(group);
    }

    /// Schedules all existing groups for newly admitted `session`.
    pub(in crate::udp::replication) fn subscribe(&mut self, session: SessionId) {
        if !self.groups.is_empty() {
            self.cursors.insert(session, 0);
        }
    }

    /// Retires `session` and reports unsubmitted actions through `events`.
    pub(in crate::udp::replication) fn depart(
        &mut self,
        session: SessionId,
        events: &EventManager,
    ) {
        self.cursors.remove(&session);
        self.pending.retain(|p| {
            if p.event.session == session && p.result.is_none() {
                events.emit(Outcome::Cancelled(p.event));
                return false;
            }
            true
        });
    }
}

/// Authenticated founding, persistence and membership delivery.
impl Hub {
    /// Reserves a title requested by `from` in `body` after identity and policy checks.
    ///
    /// # Errors
    ///
    /// Rejects false ownership, duplicate membership, invalid names or exhaustion.
    pub(super) fn found(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        let player = actor.inventory.as_ref().ok_or(Error::Index)?.0;
        let Request::CreateFaction { title, owner } = Request::decode(body, |_| None)? else {
            return Err(Error::Message);
        };
        if owner != actor.username.as_ref() || self.factions.pending.len() >= 128 {
            return Err(Error::Index);
        }
        let mut group = Group::new(player, &actor.username, title)?;
        if !self.factions.available(&group) {
            return Err(Error::Index);
        }
        let event = Event {
            session: from,
            action: Action::CreateFaction,
        };
        let mut edited = title.to_owned();
        if !self.events.permits(event, Edit::Text(&mut edited)) {
            return Ok(());
        }
        if edited != title {
            match Group::new(player, &actor.username, &edited) {
                Ok(replacement) if self.factions.available(&replacement) => group = replacement,
                _ => {
                    self.events.emit(Outcome::Rejected(event));
                    return Err(Error::Field);
                }
            }
        }
        self.factions.pending.push(Pending {
            event,
            group: Arc::new(group),
            result: None,
        });
        Ok(())
    }

    /// Publishes one `pending` result according to the worker's `committed` flag.
    fn finish_faction(&mut self, pending: Pending, committed: bool) {
        if committed {
            let next = self.factions.groups.len();
            tracing::debug!(
                player_id = pending.group.owner.0,
                client_id = pending.event.session.0,
                "faction created"
            );
            self.factions.insert(pending.group);
            for &id in self.members.keys() {
                self.factions.cursors.entry(id).or_insert(next);
            }
            self.events.emit(Outcome::Applied(pending.event));
        } else {
            self.events.emit(Outcome::Rejected(pending.event));
        }
    }

    /// Hands approved proposals to `jobs` for `reset` and paces late join delivery.
    pub(in crate::udp) fn settle_factions(&mut self, jobs: &mpsc::Sender<Work>, reset: i32) {
        let mut i = 0;
        while let Some(p) = self.factions.pending.get_mut(i) {
            if let Some(rx) = &mut p.result {
                let committed = match rx.try_recv() {
                    Ok(status) => status,
                    Err(oneshot::error::TryRecvError::Empty) => {
                        i += 1;
                        continue;
                    }
                    Err(oneshot::error::TryRecvError::Closed) => {
                        tracing::error!(
                            player_id = p.group.owner.0,
                            "lost faction transaction result"
                        );
                        false
                    }
                };
                let done = self.factions.pending.swap_remove(i);
                self.finish_faction(done, committed);
                continue;
            }
            match jobs.try_reserve() {
                Ok(permit) => {
                    let (reply, rx) = oneshot::channel();
                    p.result = Some(rx);
                    permit.send(Work::Faction(Job {
                        reset,
                        group: p.group.clone(),
                        reply,
                    }));
                }
                Err(mpsc::error::TrySendError::Full(_)) => break,
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    let done = self.factions.pending.swap_remove(i);
                    tracing::error!(
                        player_id = done.group.owner.0,
                        "database worker unavailable for faction creation"
                    );
                    self.finish_faction(done, false);
                    continue;
                }
            }
            i += 1;
        }
        let directory = &mut self.factions;
        directory.cursors.retain(|id, index| {
            let Some(actor) = self.members.get_mut(id) else {
                return false;
            };
            for group in directory.groups.iter().skip(*index).take(4) {
                let owner = actor
                    .inventory
                    .as_ref()
                    .is_some_and(|(player, _)| *player == group.owner);
                let mailbox = &mut actor.mailbox;
                if mailbox.tx.capacity() < if owner { 3 } else { 1 } {
                    return true;
                }
                if owner {
                    let channel = ChatId(self.next_private.max(6));
                    let (Some(next), Ok(join)) = (
                        channel.0.checked_add(1),
                        social::join(channel, Kind::Faction, None),
                    ) else {
                        tracing::error!(
                            player_id = group.owner.0,
                            "could not allocate faction channel"
                        );
                        actor.changes = None;
                        return false;
                    };
                    self.next_private = next;
                    mailbox.faction = Some(channel);
                    mailbox.send(join.into(), Mode::Reliable, None);
                    mailbox.send(MAIN_TAB.clone(), Mode::Reliable, None);
                }
                mailbox.send(group.snapshot.clone(), Mode::Reliable, None);
                *index += 1;
            }
            *index < directory.groups.len()
        });
    }

    /// Awaits already submitted writes during shutdown and cancels unsent reservations.
    pub(in crate::udp) async fn drain_factions(&mut self) {
        while let Some(mut pending) = self.factions.pending.pop() {
            if let Some(rx) = pending.result.take() {
                let committed=rx.await.unwrap_or_else(|error|{
                    tracing::error!(%error,player_id=pending.group.owner.0,"faction shutdown result lost");false
                });
                self.finish_faction(pending, committed);
            } else {
                self.events.emit(Outcome::Cancelled(pending.event));
            }
        }
    }
}
