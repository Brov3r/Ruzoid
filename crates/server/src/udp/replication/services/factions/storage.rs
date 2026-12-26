//! Durable account membership and display tags scoped to a single world reset.

use super::{Change, Connection, Group, HashSet, Job, PlayerId, Revision, params};
use anyhow::{Context, ensure};

/// Adds auxiliary membership and tag tables alongside existing founders on `db`.
///
/// # Errors
///
/// Reports incompatible schemas and database errors without replacing founders.
pub(super) fn initialize(db: &Connection) -> anyhow::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS faction_members(
            reset_id INTEGER NOT NULL,
            owner_id INTEGER NOT NULL,
            member_id INTEGER NOT NULL REFERENCES players(id),
            position INTEGER NOT NULL CHECK(position BETWEEN 1 AND 128),
            PRIMARY KEY(reset_id,member_id),
            UNIQUE(reset_id,owner_id,position),
            CHECK(owner_id != member_id),
            FOREIGN KEY(reset_id,owner_id) REFERENCES factions(reset_id,player_id)
        ) STRICT;
        CREATE TABLE IF NOT EXISTS faction_tags(
            reset_id INTEGER NOT NULL,
            owner_id INTEGER NOT NULL,
            tag TEXT NOT NULL CHECK(length(tag) BETWEEN 1 AND 4),
            tag_key TEXT NOT NULL,
            color INTEGER NOT NULL CHECK(color BETWEEN 0 AND 4294967295),
            PRIMARY KEY(reset_id,owner_id),
            UNIQUE(reset_id,tag_key),
            FOREIGN KEY(reset_id,owner_id) REFERENCES factions(reset_id,player_id)
        ) STRICT;",
    )?;
    Ok(())
}

/// Reconstructs an ordered, validated group without retaining SQLite references.
impl Group {
    /// Loads this founder's additional members in `reset` from `db`.
    ///
    /// `accounts` contains every previously restored founder and member.
    ///
    /// # Errors
    ///
    /// Rejects missing accounts, overlapping groups, invalid order or wire sizes.
    pub(super) fn load_members(
        &mut self,
        db: &Connection,
        reset: i32,
        accounts: &HashSet<PlayerId>,
    ) -> anyhow::Result<()> {
        let mut query = db.prepare_cached(
            "SELECT m.member_id,p.username,m.position FROM faction_members m
             LEFT JOIN players p ON p.id=m.member_id
             WHERE m.reset_id=?1 AND m.owner_id=?2 ORDER BY m.position LIMIT 129",
        )?;
        let mut rows = query.query(params![reset, self.owner.0])?;
        while let Some(row) = rows.next()? {
            let member = PlayerId(row.get(0)?);
            ensure!(
                !accounts.contains(&member)
                    && row.get::<_, i64>(2)? == i64::try_from(self.members.len() + 1)?,
                "inconsistent faction member {} for founder {}",
                member.0,
                self.owner.0
            );
            self.add(member, row.get_ref(1)?.as_str()?)?;
        }
        self.refresh()?;
        Ok(())
    }
}

/// Executes one atomic write per authorized change.
impl Job {
    /// Commits `update` only while `previous` still matches the durable group on `db`.
    ///
    /// Returns zero for a stale reservation and one for a committed update.
    /// Membership rows are rewritten in joining order to avoid position conflicts.
    ///
    /// # Errors
    ///
    /// Invalid stored rows, SQL failures and conflicting ownership roll back
    /// the entire transition, including any removed tag and member rows.
    fn revise(
        &self,
        db: &Connection,
        previous: &Group,
        update: &Revision,
    ) -> anyhow::Result<usize> {
        let tx = db.unchecked_transaction()?;
        let owner = previous.owner.0;
        let reset = self.reset;
        let tag = previous.tag.as_ref().map(|(text, _)| text.as_str());
        let color = previous.tag.as_ref().map(|(_, color)| *color);
        let current: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM factions f
             JOIN players p ON p.id=f.player_id
             LEFT JOIN faction_tags t ON t.reset_id=f.reset_id AND t.owner_id=f.player_id
             WHERE f.reset_id=?1 AND f.player_id=?2 AND f.title=?3 AND f.title_key=?4
             AND p.username=?5 AND t.tag IS ?6 AND t.tag_key IS ?7 AND t.color IS ?8)",
            params![
                reset,
                owner,
                previous.title,
                previous.key,
                previous.username,
                tag,
                tag.map(str::to_lowercase),
                color
            ],
            |row| row.get(0),
        )?;
        if !current {
            return Ok(0);
        }
        let mut stored = Group::new(previous.owner, &previous.username, &previous.title)?;
        stored.load_members(&tx, reset, &HashSet::new())?;
        if stored.members != previous.members {
            return Ok(0);
        }
        let next = &self.group;
        let key = params![reset, owner];
        if matches!(update, Revision::Rename(_)) {
            ensure!(
                tx.execute(
                    "UPDATE factions SET title=?3,title_key=?4 WHERE reset_id=?1 AND player_id=?2",
                    params![reset, owner, next.title, next.key],
                )? == 1,
                "reserved faction disappeared"
            );
        } else {
            tx.execute(
                "DELETE FROM faction_members WHERE reset_id=?1 AND owner_id=?2",
                key,
            )?;
            let disband = matches!(update, Revision::Disband(_));
            if disband || next.owner != previous.owner {
                tx.execute(
                    "DELETE FROM faction_tags WHERE reset_id=?1 AND owner_id=?2",
                    key,
                )?;
            }
            if disband {
                ensure!(
                    tx.execute(
                        "DELETE FROM factions WHERE reset_id=?1 AND player_id=?2",
                        key
                    )? == 1,
                    "reserved faction disappeared"
                );
            } else {
                if next.owner != previous.owner {
                    if tx.execute(
                        "UPDATE factions SET player_id=?3 WHERE reset_id=?1 AND player_id=?2
                         AND EXISTS(SELECT 1 FROM characters WHERE reset_id=?1 AND player_id=?3 AND slot=0)",
                        params![reset, owner, next.owner.0],
                    )? != 1 {
                        return Ok(0);
                    }
                    if let Some((text, color)) = &next.tag {
                        tx.execute(
                            "INSERT INTO faction_tags(reset_id,owner_id,tag,tag_key,color)
                             VALUES(?1,?2,?3,?4,?5)",
                            params![reset, next.owner.0, text, text.to_lowercase(), color],
                        )?;
                    }
                }
                let mut insert = tx.prepare_cached(
                    "INSERT INTO faction_members(reset_id,owner_id,member_id,position)
                     VALUES(?1,?2,?3,?4)",
                )?;
                for (offset, (account, _)) in next.members.iter().enumerate() {
                    insert.execute(params![
                        reset,
                        next.owner.0,
                        account.0,
                        i64::try_from(offset + 1)?
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(1)
    }

    /// Rechecks the group and affected account on the connection owner `db`.
    ///
    /// Returns one affected row on success, zero for an obsolete reservation.
    ///
    /// # Errors
    ///
    /// Reports an incomplete proposal or failed SQLite statement.
    pub(super) fn write(&self, db: &Connection) -> anyhow::Result<usize> {
        let g = &self.group;
        Ok(match self.change {
            Change::Revise {
                ref previous,
                ref update,
                ..
            } => self.revise(db, previous, update)?,
            Change::Create => db.execute(
                "INSERT INTO factions(reset_id,player_id,title,title_key)
                 SELECT ?1,p.id,?3,?4 FROM players p JOIN characters c ON c.player_id=p.id
                 WHERE p.id=?2 AND p.username=?5 AND c.reset_id=?1 AND c.slot=0
                 AND NOT EXISTS(SELECT 1 FROM faction_members WHERE reset_id=?1 AND member_id=?2)
                 ON CONFLICT DO NOTHING",
                params![self.reset, g.owner.0, g.title, g.key, g.username],
            )?,
            Change::Tag(_) => {
                let (tag, color) = g.tag.as_ref().context("missing reserved faction tag")?;
                db.execute(
                    "INSERT INTO faction_tags(reset_id,owner_id,tag,tag_key,color)
                     SELECT ?1,?2,?4,?5,?6 FROM factions f
                     JOIN players p ON p.id=f.player_id
                     WHERE f.reset_id=?1 AND f.player_id=?2 AND f.title=?3 AND p.username=?7
                     ON CONFLICT(reset_id,owner_id) DO UPDATE SET
                        tag=excluded.tag,tag_key=excluded.tag_key,color=excluded.color",
                    params![
                        self.reset,
                        g.owner.0,
                        g.title,
                        tag,
                        tag.to_lowercase(),
                        color,
                        g.username
                    ],
                )?
            }
            Change::Member { .. } => {
                let (id, name) = g
                    .members
                    .last()
                    .context("missing reserved faction member")?;
                db.execute(
                    "INSERT INTO faction_members(reset_id,owner_id,member_id,position)
                     SELECT ?1,?2,?4,?6 FROM factions f
                     JOIN players p ON p.id=?4 JOIN characters c ON c.player_id=p.id
                     WHERE f.reset_id=?1 AND f.player_id=?2 AND f.title=?3
                     AND p.username=?5 AND c.reset_id=?1 AND c.slot=0
                     AND NOT EXISTS(SELECT 1 FROM factions WHERE reset_id=?1 AND player_id=?4)
                     AND (SELECT count(*) FROM faction_members WHERE reset_id=?1 AND owner_id=?2)=?6-1
                     ON CONFLICT DO NOTHING",
                    params![self.reset,g.owner.0,g.title,id.0,name,i64::try_from(g.members.len())?],
                )?
            }
        })
    }
}
