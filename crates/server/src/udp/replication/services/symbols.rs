//! Public map textures owned by authenticated accounts, with ordered replay.

use super::*;
use crate::udp::auth::Work;
use anyhow::ensure;
use protocol::symbols::{Icon, Operation, Request as SymbolRequest, SymbolId, withdrawal};
use rusqlite::{Connection, params};
use std::collections::{BTreeMap, VecDeque};
use tokio::sync::oneshot;
use world::simulation::PlayerId;

/// Hard cap on persisted public symbols in one reset, including reserved additions.
const LIMIT: usize = 128;
/// Maximum number of live shared records per authenticated author.
const OWNER_LIMIT: usize = 32;

/// Validates the texture identifier of `icon` against Build 42.23.0 MapSymbolDefinitions.
fn supported(icon: Icon<'_>) -> bool {
    matches!(
        icon.name(),
        "Anvil"
            | "Apple"
            | "Armor"
            | "ArrowEast"
            | "ArrowNorth"
            | "ArrowNorthEast"
            | "ArrowNorthWest"
            | "ArrowSouth"
            | "ArrowSouthEast"
            | "ArrowSouthWest"
            | "ArrowWest"
            | "Asterisk"
            | "Axe"
            | "Baseball"
            | "Bed"
            | "Bird"
            | "Boat"
            | "Bomb"
            | "Book"
            | "Bullets"
            | "Burger"
            | "Checkmark"
            | "Chicken"
            | "Circle"
            | "Club"
            | "Columns"
            | "Cow"
            | "Cross"
            | "CrossedSwords"
            | "Deer"
            | "Diamond"
            | "DollarSign"
            | "Door"
            | "Egg"
            | "Exclamation"
            | "Eye"
            | "FaceDead"
            | "FaceHappy"
            | "FaceSad"
            | "Fire"
            | "Fish"
            | "Flower"
            | "Fuel"
            | "Furnace"
            | "Garbage"
            | "Gears"
            | "Gun"
            | "Hammer"
            | "Heart"
            | "Heartbroken"
            | "House"
            | "Key"
            | "Knife"
            | "KnifeFork"
            | "Ladder"
            | "Leaf"
            | "Lightbulb"
            | "Lightning"
            | "Lock"
            | "MedCross"
            | "Moon"
            | "Pawprint"
            | "Pig"
            | "Pill"
            | "Police"
            | "Question"
            | "Rabbit"
            | "Raccoon"
            | "Radiation"
            | "Rodent"
            | "Sheep"
            | "Shirt"
            | "Skull"
            | "Skyscraper"
            | "Snowflake"
            | "Spade"
            | "Star"
            | "SteeringWheel"
            | "Sun"
            | "Target"
            | "Tent"
            | "Tire"
            | "Trap"
            | "Tree"
            | "Triangle"
            | "Turkey"
            | "VHS"
            | "Waves"
            | "Wrench"
            | "X"
            | "Z"
    )
}

/// A committed icon and its introduction for a future map viewer.
struct Record {
    /// Immutable account key independent of the current online slot.
    owner: PlayerId,
    /// Complete validated texture fields, without packet metadata.
    fields: Body,
    /// Immutable command 3 announcement with the assigned ID.
    intro: Body,
}

/// A successful database write, ready to publish on the tick.
struct Publication {
    /// Generated or already existing public key.
    id: SymbolId,
    /// Absent for deletion or privatization.
    record: Option<Record>,
    /// Ordered change for viewers already present at publication.
    message: Body,
}

/// A proposal tied to its source session until accepted by the SQLite worker.
struct Pending {
    /// Exactly one decision for this operation.
    event: Event,
    /// Stable account checked again immediately before submission.
    owner: PlayerId,
    /// Validated fields on creation or replacement.
    fields: Option<Body>,
    /// Sole reply path after the worker accepts this proposal.
    result: Option<oneshot::Receiver<Option<Publication>>>,
}

/// Tick-owned public symbol state with bounded per-viewer replay.
#[derive(Default)]
pub(in crate::udp) struct Directory {
    /// Only a completed startup read enables changes.
    reset: Option<i32>,
    /// Active public records in increasing ID order.
    entries: BTreeMap<SymbolId, Record>,
    /// At most one proposal or pending receipt per account.
    pending: Vec<Pending>,
    /// Initial introductions followed by ordered changes, keyed by generation.
    queued: HashMap<SessionId, VecDeque<Body>>,
}

/// Admission, reset-scoped validation and bounded dissemination.
impl Directory {
    /// Loads the active `reset` using `db` on the startup worker.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent schemas, invalid ownership, malformed texture
    /// data, ambiguous records and exhausted quotas before any admission.
    pub(in crate::udp) fn load(db: &Connection, reset: i32) -> anyhow::Result<Self> {
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS world_map_icons(
            symbol_id INTEGER PRIMARY KEY AUTOINCREMENT CHECK(symbol_id BETWEEN 1 AND 2147483647),
            reset_id INTEGER NOT NULL,
            owner_id INTEGER NOT NULL REFERENCES players(id),
            icon BLOB NOT NULL CHECK(length(icon) BETWEEN 33 AND 72),
            UNIQUE(reset_id,owner_id,icon)
        ) STRICT;",
        )?;
        let mut query = db.prepare(
            "SELECT s.symbol_id,s.owner_id,
              CASE WHEN length(CAST(p.username AS BLOB)) BETWEEN 1 AND 128 THEN p.username END,
              CASE WHEN length(s.icon) BETWEEN 33 AND 72 THEN s.icon END
            FROM world_map_icons s LEFT JOIN players p ON p.id=s.owner_id
            WHERE s.reset_id=?1 ORDER BY s.symbol_id LIMIT ?2",
        )?;
        let mut rows = query.query(params![reset, i64::try_from(LIMIT + 1)?])?;
        let mut result = Self {
            reset: Some(reset),
            ..Self::default()
        };
        while let Some(row) = rows.next()? {
            let id = SymbolId(row.get(0)?);
            let owner = PlayerId(row.get(1)?);
            let author: String = row.get(2)?;
            let bytes: Vec<u8> = row.get(3)?;
            let icon = Icon::read(&bytes)?;
            ensure!(
                owner.0 > 0
                    && crate::accounts::validate_name(&author, true).is_ok()
                    && supported(icon),
                "invalid map symbol owner or texture"
            );
            ensure!(
                result.entries.len() < LIMIT && result.count(owner) < OWNER_LIMIT,
                "too many public map icons"
            );
            let intro = icon.publish(id, &author, false)?.into();
            let record = Record {
                owner,
                fields: bytes.into(),
                intro,
            };
            ensure!(
                result.entries.insert(id, record).is_none(),
                "duplicate map symbol ID"
            );
        }
        Ok(result)
    }

    /// Counts live records belonging to `owner` within the bounded world set.
    fn count(&self, owner: PlayerId) -> usize {
        self.entries.values().filter(|v| v.owner == owner).count()
    }

    /// Queues existing icons in stable order for `session` after map loading.
    pub(in crate::udp::replication) fn subscribe(&mut self, session: SessionId) {
        if !self.entries.is_empty() {
            self.queued.insert(
                session,
                self.entries.values().map(|r| r.intro.clone()).collect(),
            );
        }
    }

    /// Discards remaining playback for the departing `session`.
    pub(in crate::udp::replication) fn depart(&mut self, session: SessionId) {
        self.queued.remove(&session);
    }
}

/// One authenticated mutation on the serial database owner.
pub(in crate::udp) struct Job {
    /// World reset fixed by the startup read.
    reset: i32,
    /// Validated account owning the icon.
    owner: PlayerId,
    /// Authenticated spelling for public metadata.
    author: Box<str>,
    /// Target and mutation selected by the authenticated request.
    operation: Operation,
    /// Validated icon geometry and texture, absent for withdrawal.
    fields: Option<Body>,
    /// Single terminal answer to the tick.
    reply: oneshot::Sender<Option<Publication>>,
}

/// Serializes acceptance and constructs all outgoing data before commit.
impl Job {
    /// Writes one change on `db` and sends the sole result to its world owner.
    pub(in crate::udp) fn run(self, db: &mut Connection) {
        let result = match self.commit(db) {
            Ok(publication) => Some(publication),
            Err(error) => {
                tracing::error!(%error,player_id=self.owner.0,reset_id=self.reset,operation=?self.operation,"map symbol transaction failed");
                None
            }
        };
        if self.reply.send(result).is_err() {
            tracing::error!(player_id = self.owner.0, "map symbol receipt dropped");
        }
    }

    /// Commits the checked owner operation to `db` and returns its announcement.
    ///
    /// # Errors
    ///
    /// SQLite, stale-account, missing-record and encoding failures roll back the mutation.
    fn commit(&self, db: &mut Connection) -> anyhow::Result<Publication> {
        let tx = db.transaction()?;
        let owner = self.owner;
        let reset = self.reset;
        ensure!(
            tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM players WHERE id=?1 AND username=?2)",
                params![owner.0, self.author],
                |row| row.get::<_, bool>(0)
            )?,
            "unknown map author"
        );
        let result = match self.operation {
            Operation::Add | Operation::Edit(_) => {
                let fields = self.fields.as_ref().ok_or(Error::Field)?;
                let icon = Icon::read(fields)?;
                let id = if let Operation::Edit(id) = self.operation {
                    ensure!(tx.execute("UPDATE world_map_icons SET icon=?1 WHERE reset_id=?2 AND owner_id=?3 AND symbol_id=?4",params![&**fields,reset,owner.0,id.0])?==1,"missing owned icon");
                    id
                } else {
                    tx.execute(
                        "INSERT INTO world_map_icons(reset_id,owner_id,icon) VALUES(?1,?2,?3)",
                        params![reset, owner.0, &**fields],
                    )?;
                    SymbolId(i32::try_from(tx.last_insert_rowid())?)
                };
                let intro: Body = icon.publish(id, &self.author, false)?.into();
                let message = if self.operation == Operation::Add {
                    intro.clone()
                } else {
                    icon.publish(id, &self.author, true)?.into()
                };
                Publication {
                    id,
                    record: Some(Record {
                        owner,
                        fields: fields.clone(),
                        intro,
                    }),
                    message,
                }
            }
            Operation::Remove(id) | Operation::Private(id) => {
                ensure!(tx.execute("DELETE FROM world_map_icons WHERE reset_id=?1 AND owner_id=?2 AND symbol_id=?3",params![reset,owner.0,id.0])?==1,"missing owned icon");
                Publication {
                    id,
                    record: None,
                    message: withdrawal(id, matches!(self.operation, Operation::Private(_)))?
                        .into(),
                }
            }
        };
        tx.commit()?;
        Ok(result)
    }
}

/// Returns the current account of a fully admitted `actor`.
fn account(actor: &Presence) -> Option<PlayerId> {
    actor.changes.as_ref()?;
    actor.inventory.as_ref().map(|(owner, _)| *owner)
}

/// Authenticated requests and serialized owner transitions.
impl Hub {
    /// Stages a validated public icon change in `body` from `session`.
    ///
    /// # Errors
    ///
    /// Rejects missing authority, unsupported forms, quota overflow, simultaneous
    /// changes and unknown or foreign targets before dispatch.
    pub(super) fn change_symbol(&mut self, session: SessionId, body: &[u8]) -> Result<(), Error> {
        let request = SymbolRequest::decode(body)?;
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        let owner = account(actor).ok_or(Error::Index)?;
        let directory = &mut self.symbols;
        if directory.reset.is_none() || directory.pending.iter().any(|entry| entry.owner == owner) {
            return Err(Error::Index);
        }
        if request.icon.is_some_and(|icon| !supported(icon))
            || request
                .author
                .is_some_and(|name| name != actor.username.as_ref())
        {
            return Err(Error::Field);
        }
        let fields = request.icon.map(Icon::fields);
        match request.operation {
            Operation::Add => {
                let reserved = directory
                    .pending
                    .iter()
                    .filter(|entry| matches!(entry.event.action, Action::MapSymbol(Operation::Add)))
                    .count();
                if directory.entries.len() + reserved >= LIMIT
                    || directory.count(owner) >= OWNER_LIMIT
                {
                    return Err(Error::Length);
                }
            }
            Operation::Edit(id) | Operation::Private(id) | Operation::Remove(id) => {
                let entry = directory
                    .entries
                    .get(&id)
                    .filter(|e| e.owner == owner)
                    .ok_or(Error::Index)?;
                if let Some(icon) = request.icon
                    && icon.name() != Icon::read(&entry.fields)?.name()
                {
                    return Err(Error::Field);
                }
            }
        }
        if let Some(bytes) = fields
            && directory
                .entries
                .values()
                .any(|e| e.owner == owner && &*e.fields == bytes)
        {
            return Ok(());
        }
        let event = Event {
            session,
            action: Action::MapSymbol(request.operation),
        };
        if self.events.permits(event, Edit::None) {
            directory.pending.push(Pending {
                event,
                owner,
                fields: fields.map(Into::into),
                result: None,
            });
        }
        Ok(())
    }

    /// Applies a confirmed `result` once and publishes the outcome for `event`.
    fn finish_symbol(&mut self, event: Event, result: Option<Publication>) {
        let Some(Publication {
            id,
            record,
            message,
        }) = result
        else {
            self.events.emit(Outcome::Rejected(event));
            return;
        };
        match record {
            Some(entry) => {
                self.symbols.entries.insert(id, entry);
            }
            None => {
                self.symbols.entries.remove(&id);
            }
        }
        for (&session, member) in &mut self.members {
            if account(member).is_none() {
                continue;
            }
            let queue = self.symbols.queued.entry(session).or_default();
            if queue.len() >= 2 * LIMIT {
                tracing::debug!(
                    client_id = session.0,
                    "public icon playback exceeded session budget"
                );
                member.changes = None;
            } else {
                queue.push_back(message.clone());
            }
        }
        self.events.emit(Outcome::Applied(event));
    }

    /// Processes existing receipts, queues ready `jobs` and paces late viewers.
    pub(in crate::udp) fn settle_symbols(&mut self, jobs: &mpsc::Sender<Work>) {
        if self.symbols.pending.is_empty() && self.symbols.queued.is_empty() {
            return;
        }
        let Some(reset) = self.symbols.reset else {
            return;
        };
        let mut pending = std::mem::take(&mut self.symbols.pending);
        pending.retain_mut(|p| {
            if let Some(rx) = &mut p.result {
                match rx.try_recv() {
                    Ok(result) => self.finish_symbol(p.event, result),
                    Err(oneshot::error::TryRecvError::Empty) => return true,
                    Err(oneshot::error::TryRecvError::Closed) => {
                        tracing::error!(
                            player_id = p.owner.0,
                            "map symbol worker closed before receipt"
                        );
                        self.finish_symbol(p.event, None);
                    }
                }
                return false;
            }
            let Some(actor) = self
                .members
                .get(&p.event.session)
                .filter(|a| account(a) == Some(p.owner))
            else {
                self.finish_symbol(p.event, None);
                return false;
            };
            let Action::MapSymbol(operation) = p.event.action else {
                tracing::error!(player_id = p.owner.0, "unexpected pending map operation");
                self.finish_symbol(p.event, None);
                return false;
            };
            match jobs.try_reserve() {
                Ok(permit) => {
                    let (reply, rx) = oneshot::channel();
                    permit.send(Work::Symbol(Job {
                        reset,
                        owner: p.owner,
                        author: actor.username.clone(),
                        operation,
                        fields: p.fields.take(),
                        reply,
                    }));
                    p.result = Some(rx);
                    true
                }
                Err(mpsc::error::TrySendError::Full(_)) => true,
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    self.finish_symbol(p.event, None);
                    false
                }
            }
        });
        self.symbols.pending = pending;
        self.symbols.queued.retain(|session, queue| {
            let Some(member) = self.members.get(session).filter(|a| account(a).is_some()) else {
                return false;
            };
            for _ in 0..4 {
                let Some(body) = queue.front() else { break };
                if !member.mailbox.inventory(body.clone(), 0) {
                    break;
                }
                queue.pop_front();
            }
            !queue.is_empty()
        });
    }

    /// Waits only for submitted writes after the listener and memberships close.
    pub(in crate::udp) async fn drain_symbols(&mut self) {
        for pending in std::mem::take(&mut self.symbols.pending) {
            let result = match pending.result {
                Some(rx) => rx.await.unwrap_or_else(|error| {
                    tracing::error!(%error, player_id = pending.owner.0, "map symbol receipt closed during shutdown");
                    None
                }),
                None => None,
            };
            self.finish_symbol(pending.event, result);
        }
    }
}
