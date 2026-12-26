//! Public skill refresh and private, consented inspection of one living survivor.

use super::{Action, Error, Event, Hub, Instant, Mode, Notice, SessionId};
use crate::udp::join::overall_health;
use protocol::{
    connect::{Incoming, RemotePerks},
    objects::{
        Request,
        inspection::{self, Part, Summary},
    },
};

/// Resolves each request against the current owner of the saved character.
impl Hub {
    /// Declines the pending request for responder `from` using client ID 37 `body`.
    ///
    /// Refusal does not grant, revoke or reveal any independent consent.
    /// A veto retains the invitation. Neither path queues a reply.
    ///
    /// # Errors
    ///
    /// Rejects invalid framing, nonprimary slots, absent or expired invitations
    /// and requests naming an unrelated or disconnected generation.
    pub(super) fn decline_medical(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        use protocol::reference::{Direction, Value, decode};
        if !matches!(body, [0x86, 0, 37, _, _, _, _]) {
            return Err(Error::Message);
        }
        let fields = decode(body, Direction::Client).map_err(|_| Error::Field)?;
        let [Value::I16(0), Value::I16(target)] = fields.as_slice() else {
            return Err(Error::Field);
        };
        let responder = self.members.get(&from).ok_or(Error::Index)?;
        let (peer, expiry) = responder.mailbox.invitation.ok_or(Error::Field)?;
        if peer == from
            || expiry <= Instant::now()
            || self.members.get(&peer).is_none_or(|p| p.id.0 != *target)
        {
            return Err(Error::Field);
        }
        let event = Event {
            session: from,
            action: Action::MedicalDecline(peer),
        };
        let mailbox = &mut self.members.get_mut(&from).ok_or(Error::Index)?.mailbox;
        self.events.run(event, || {
            mailbox.invitation = None;
            Ok(())
        })
    }

    /// Uses a validated `body` from `from` to refresh observers with saved levels.
    ///
    /// # Errors
    ///
    /// Rejects invalid skill reports, inactive generations and invalid saved XP.
    pub(super) fn perks(&self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let Incoming::SyncPerks { .. } = Incoming::decode(body)? else {
            return Err(Error::Message);
        };
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Field)?;
        let xp = inventory.experience().map_err(|_| Error::Field)?;
        let level = |name: &str| {
            xp.levels
                .iter()
                .find_map(|(skill, value)| (skill == name).then_some(*value))
        };
        let report = RemotePerks {
            player: actor.id,
            sneak: u8::try_from(level("Sneak").unwrap_or(0)).map_err(|_| Error::Field)?,
            strength: u8::try_from(level("Strength").ok_or(Error::Field)?)
                .map_err(|_| Error::Field)?,
            fitness: u8::try_from(level("Fitness").ok_or(Error::Field)?)
                .map_err(|_| Error::Field)?,
        }
        .encode()?;
        self.events.run(
            Event {
                session: from,
                action: Action::Perks,
            },
            || {
                self.nearby(from, actor.id, report.to_vec(), Mode::Reliable);
                Ok(())
            },
        )
    }

    /// Serves at most one health snapshot to `from` for the grant identified by `body`.
    ///
    /// A stop clears unused consent. Neither request type authorizes treatment.
    ///
    /// # Errors
    ///
    /// Rejects invalid, distant, stale, expired or unconsented requests. A
    /// saturated delivery queue leaves the one-use grant unspent.
    pub(super) fn inspect(&mut self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let Request::Inspect { start, subject } = Request::decode(body)? else {
            return Err(Error::Message);
        };
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        let (peer, expiry) = actor.mailbox.consent.ok_or(Error::Field)?;
        let patient = self.members.get(&peer).ok_or(Error::Index)?;
        if peer == from || patient.id != subject {
            return Err(Error::Index);
        }
        if !start {
            self.members
                .get_mut(&from)
                .ok_or(Error::Index)?
                .mailbox
                .consent = None;
            return Ok(());
        }
        if expiry <= Instant::now()
            || !self.index.visible(from, peer)
            || actor.position[2].floor() != patient.position[2].floor()
            || (actor.position[0] - patient.position[0]).abs() > 2.0
            || (actor.position[1] - patient.position[1]).abs() > 2.0
        {
            return Err(Error::Field);
        }
        let (_, inventory) = patient.inventory.as_ref().ok_or(Error::Field)?;
        let health = inventory.health();
        let summary = Summary {
            health: overall_health(health),
            pain: 0,
            fake_infection: false,
            infection: 0.0,
        };
        let mut parts = [Part::default(); 17];
        for ((index, part), saved) in (0u8..).zip(&mut parts).zip(inventory.body_parts()) {
            part.index = index;
            part.health = Some(saved.health);
            if saved.injuries[2] || saved.symptoms[2] > 0.0 {
                part.scratched = Some(saved.injuries[2]);
                part.scratch_time = Some(saved.symptoms[2]);
            }
            if let Some(level) = saved.infection {
                part.infection = Some(level);
                part.infected = Some(true);
            }
            if let Some(bandage) = &saved.bandage {
                part.bandaged = Some(true);
                part.bandage_life = Some(bandage.life);
                part.bandage = Some(&bandage.kind);
                part.bandage_xp = Some(saved.stitches[1]);
            }
        }
        let report = inspection::update(actor.id, subject, Some(summary), &parts)?;
        let event = Event {
            session: from,
            action: Action::Inspection { subject: peer },
        };
        let mailbox = &mut self.members.get_mut(&from).ok_or(Error::Index)?.mailbox;
        self.events.run(event, || {
            let permit = mailbox.tx.try_reserve().map_err(|_| Error::Length)?;
            mailbox.consent = None;
            permit.send(Notice {
                body: report.into(),
                mode: Mode::Reliable,
                subject: Some((subject, peer)),
            });
            Ok(())
        })
    }
}
