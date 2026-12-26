//! Timed root-inventory crafting with complete candidate snapshots.

use super::*;
use crate::profiles::Recipe;
use protocol::equipment::Handcraft;

/// Authorizes each fresh handcraft reference only once on the tick owner.
impl Hub {
    /// Validates a complete `body` against the generation in `session`.
    ///
    /// Unsupported recipes and unavailable resources receive a private
    /// rejection before policy. Search-list containers convey no permission.
    ///
    /// # Errors
    ///
    /// Rejects malformed requests, stale references or failed delivery.
    pub(super) fn handcraft(&mut self, session: SessionId, body: &[u8]) -> Result<(), Error> {
        let actor = self.members.get(&session).ok_or(Error::Index)?;
        let request = Handcraft::decode(body, actor.id).map_err(|_| Error::Field)?;
        let reference = request.action;
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Field)?;
        let definitions = self.items.definitions.as_deref().ok_or(Error::Field)?;
        if !fresh(actor, reference, false) {
            return Err(Error::Field);
        }
        let Some(recipe) = Recipe::plan(request.recipe, inventory, request.item, definitions)
        else {
            let actor = self.members.get_mut(&session).ok_or(Error::Index)?;
            actor.completed[0] = Some(reference);
            return Self::refuse(actor, reference, false);
        };
        let prepared = self.items.prepare_craft(session, actor, request, recipe);
        self.approve_timed(session, reference, recipe.duration(), prepared)
    }
}

/// Stamps a staged completion only after a worker permit is available.
impl Pending {
    /// Counts one validated `recipe` for `actor` at active world time `elapsed`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent staged responses, invalid clocks and unencodable
    /// owner updates. The caller discards the entire proposal on error.
    pub(super) fn stamp_craft(
        &mut self,
        actor: &Presence,
        recipe: Recipe,
        elapsed: Duration,
    ) -> Result<(), Error> {
        let Replies::Items(messages) = &mut self.replies else {
            return Err(Error::Field);
        };
        self.next.record_craft(recipe.key(), actor.lived(elapsed))?;
        self.replies = Replies::Supplement {
            delta: self.next.sync_crafts(actor.id)?.into(),
            ordered: std::mem::take(messages)
                .into_iter()
                .map(|message| (1, message))
                .collect(),
        };
        Ok(())
    }
}

/// Builds private additions and consumption without modifying inventory.
impl Store {
    /// Checks the selected `recipe` against `request` and the live `actor`.
    ///
    /// The caller verifies `session` and freshness. Returns the acceptance
    /// and a candidate snapshot with all responses staged until commit.
    ///
    /// # Errors
    ///
    /// Rejects unavailable items, held inputs, unsupported outputs, identity
    /// collisions, excessive inventory size or unencodable replies.
    fn prepare_craft(
        &self,
        session: SessionId,
        actor: &Presence,
        request: Handcraft<'_>,
        recipe: Recipe,
    ) -> Result<(Body, Pending), Error> {
        let (_, inventory) = actor.inventory.as_ref().ok_or(Error::Field)?;
        let definitions = self.definitions.as_deref().ok_or(Error::Field)?;
        let item = request.item;
        if !recipe.accepts(inventory, item) {
            return Err(Error::Field);
        }
        let mut next = inventory.clone();
        next.take(item)?;
        let start = next.items().len();
        for _ in 0..recipe.quantity {
            let id = instance()?;
            if id == item {
                return Err(Error::Field);
            }
            next.insert(Clothing::loot(id, recipe.output(), definitions)?)?;
        }
        if !next.can_record_craft(recipe.key()) {
            return Err(Error::Length);
        }
        let action = request.action;
        let player = actor.id;
        let target = Container::Inventory(Actor::Online(player));
        let mut replies = Vec::new();
        // Twelve 24-byte groups fit one ordered record at the minimum MTU.
        for batch in next.items().get(start..).ok_or(Error::Index)?.chunks(12) {
            let groups = batch
                .iter()
                .map(|result| Group {
                    item: result.item(),
                    second: None,
                })
                .collect();
            replies.push(encode(Packet::Add { target, groups })?);
        }
        replies.push(encode(Packet::Remove { target, item })?);
        replies.push(encode(Packet::TimedResult {
            action,
            player,
            duration: None,
        })?);
        let duration = recipe.duration();
        let accept = encode(Packet::TimedResult {
            action,
            player,
            duration: Some(i64::try_from(duration.as_millis()).map_err(|_| Error::Length)?),
        })?;
        Ok((
            accept,
            Pending {
                event: Event {
                    session,
                    action: Action::Craft {
                        reference: action,
                        item,
                        recipe,
                    },
                },
                reference: Some(action),
                deadline: Instant::now() + duration,
                next,
                appearance: None,
                clothing: None,
                visuals: None,
                hands: None,
                transaction: false,
                replies: Replies::Items(replies),
                transfer: None,
                placements: Vec::new(),
                result: None,
            },
        ))
    }
}
