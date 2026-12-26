//! Private survivor injuries, dressings and matching body and stat snapshots.

use super::{Arc, Clothing, Error, Inventory, OnlineId};
use crate::{
    equipment::ApplyBandage,
    vitals::{Damage, Part, Snapshot, State},
};

/// Keeps the staged save and owner snapshot consistent across equipment changes.
impl Inventory {
    /// Stages the consumption and application in `request` with validated rag `life`.
    ///
    /// Rechecks the owned instance and selected wound. The original owner
    /// remains unchanged. Save the result before notifying the owner.
    ///
    /// # Errors
    ///
    /// Rejects unowned or equipped items, inappropriate dressings, inactive
    /// injuries, invalid lifetimes and profiles exceeding the local size bound.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::Inventory, equipment::ApplyBandage, login::Error};
    /// fn dress(player: &Inventory, request: ApplyBandage) -> Result<Vec<u8>, Error> {
    ///     let staged = player.with_rag(request, 2.75)?;
    ///     assert!(staged.get(request.item).is_none());
    ///     staged.to_character()
    /// }
    /// ```
    pub fn with_rag(&self, request: ApplyBandage, life: f32) -> Result<Self, Error> {
        let item = self.get(request.item).ok_or(Error::Index)?;
        if request.action.0 == 0
            || item.garment().kind != "Base.RippedSheets"
            || self.held(request.item)
            || self.worn(request.item)
        {
            return Err(Error::Field);
        }
        let mut staged = self.clone();
        staged.take(request.item)?;
        Arc::make_mut(&mut staged.original)
            .body
            .change_dressing(usize::from(request.part), Some(life))?;
        if staged.size() > crate::character::MAX_SAVE {
            return Err(Error::Length);
        }
        Ok(staged)
    }

    /// Uncovers the glass wound on `part` and returns the supplied fresh `rag`.
    ///
    /// The caller assigns a new server-owned identity and reserves it at
    /// commit. The wound keeps its previous glass, timers and spent XP gate.
    ///
    /// # Errors
    ///
    /// Rejects missing or depleted dressings, other item types, duplicate
    /// identities, exhausted inventory capacity and unrepresentable saves.
    /// The original inventory is unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing,Inventory}, login::Error};
    /// fn uncover(player: &Inventory, rag: Clothing) -> Result<Inventory, Error> {
    ///     let id = rag.id();
    ///     let next = player.without_rag(3, rag)?;
    ///     assert!(next.get(id).is_some());
    ///     assert!(next.body_parts()[3].bandage.is_none());
    ///     Ok(next)
    /// }
    /// ```
    pub fn without_rag(&self, part: u8, rag: Clothing) -> Result<Self, Error> {
        if rag.garment().kind != "Base.RippedSheets"
            || rag.equipped
            || rag.record.fields != super::HOUSEHOLD_FIELDS
        {
            return Err(Error::Field);
        }
        let mut staged = self.clone();
        Arc::make_mut(&mut staged.original)
            .body
            .change_dressing(usize::from(part), None)?;
        staged.insert(rag)?;
        Ok(staged)
    }

    /// Projects the dressing changes on `part` for the committed `owner`.
    ///
    /// This reliable ID 298 uses the mask selected by ISApplyBandage.
    /// Send [Self::damage_snapshot] as well for the omitted scratch fields.
    ///
    /// # Errors
    ///
    /// Rejects invalid identities, absent or untreated wounds and
    /// unsupported dressing states.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::Inventory, connected::OnlineId, login::Error};
    /// fn notify(committed: &Inventory, patient: OnlineId) -> Result<Vec<u8>, Error> {
    ///     committed.sync_dressing(patient, 3)
    /// }
    /// ```
    pub fn sync_dressing(&self, owner: OnlineId, part: u8) -> Result<Vec<u8>, Error> {
        use crate::reference::{
            Direction,
            Value::{Bool, F32, I16, I64, U8, Utf},
            encode,
        };
        let index = usize::from(part);
        let wound = self.body_parts().get(index).ok_or(Error::Index)?;
        if !wound.treated(index) {
            return Err(Error::Field);
        }
        let [cut, bitten, _] = wound.injuries;
        let [bleeding, deep, _, infected] = wound.conditions;
        let [_, xp, stitched] = wound.stitches;
        let [cut_time, bite_time, _, bleeding_time, _, _, deep_time] = wound.symptoms;
        let (life, kind) = wound
            .bandage
            .as_ref()
            .map_or((0.0, ""), |rag| (rag.life, rag.kind.as_str()));
        encode(
            298,
            Direction::Server,
            &[
                I16(owner.0),
                U8(part),
                I64(0x00c0_0196_6b8e),
                Bool(wound.bandage.is_some()),
                Bool(bitten),
                Bool(bleeding),
                Bool(stitched),
                Bool(deep),
                Bool(infected),
                F32(life),
                F32(bite_time),
                Bool(false), // The supported clean rag contains no alcohol.
                F32(bleeding_time),
                F32(deep_time),
                F32(wound.stitch_time),
                Utf(kind),
                Bool(xp),
                Bool(cut),
                F32(cut_time),
            ],
        )
        .map_err(|_| Error::Field)
    }

    /// Reads the validated version-253 stats in `CharacterStat.ORDERED_STATS` order.
    ///
    /// # Errors
    ///
    /// Rejects truncated, oversized or non-finite statistic records.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::Inventory, login::Error};
    /// fn idleness(player: &Inventory) -> Result<f32, Error> {
    ///     Ok(player.saved_stats()?[8])
    /// }
    /// ```
    pub fn saved_stats(&self) -> Result<[f32; 24], Error> {
        let body = &self.original.body;
        let mut stats = [0.0; 24];
        let mut saved =
            crate::create::Reader(body.before.get(5..body.damage.start).ok_or(Error::Length)?);
        for value in &mut stats {
            *value = saved.number(f32::MIN, f32::MAX)?;
        }
        if !saved.0.is_empty() {
            return Err(Error::Length);
        }
        Ok(stats)
    }

    /// Returns the private ID 168 with the saved statistics of `owner`.
    ///
    /// Use for the periodic owner update or after [Self::with_rag] for a
    /// hemophobic survivor. The save includes nutrition after the kill count.
    ///
    /// # Errors
    ///
    /// Rejects invalid online identities or unsupported save layouts.
    pub fn treatment_stats(&self, owner: OnlineId) -> Result<Vec<u8>, Error> {
        let body = &self.original.body;
        let stats = self.saved_stats()?;
        let mut nutrition = [0.0; 5];
        let mut food = body.after.get(4..).ok_or(Error::Length)?;
        for value in &mut nutrition {
            *value = f32::from_be_bytes(crate::login::take(&mut food)?);
        }
        let mut history = crate::create::Reader(&body.history);
        history.bytes(1 + 8 * 4)?; // Fire flag and eight medication fields.
        if history.int()? != 0 {
            return Err(Error::Field); // No supported read-book records.
        }
        history.bytes(4)?; // Infection power.
        let recipes = usize::try_from(history.int()?).map_err(|_| Error::Length)?;
        if recipes > history.0.len() / 2 {
            return Err(Error::Length);
        }
        for _ in 0..recipes {
            history.text()?;
        }
        history.int()?; // Last hour slept.
        let time_since_last_smoke = history.number(0.0, f32::MAX)?;
        let saved = body.before.get(body.damage.clone()).ok_or(Error::Length)?;
        let main = Damage::saved(saved, 0).map_err(|_| Error::Field)?.main;
        Snapshot {
            player: owner,
            state: State::Stats {
                stats,
                nutrition,
                time_since_last_smoke,
                main,
            },
        }
        .encode()
        .map_err(|_| Error::Field)
    }

    /// Returns whether both hands are empty or hold verified plain supplies.
    ///
    /// An equipped ComboItem such as a rag cannot prevent a glass injury.
    /// A missing root item or a different record family prevents the strike.
    /// See [Self::with_window_wound] for an example of the injury operation.
    pub fn exposed_hands(&self) -> bool {
        self.hand_ids().into_iter().flatten().all(|id| {
            self.get(id).is_some_and(|item| {
                let record = &item.record;
                record.fields == super::HOUSEHOLD_FIELDS
                    && record.location.is_empty()
                    && record.bag.is_none()
            })
        })
    }

    /// Stages a window wound on a healthy hand or forearm at `index`.
    ///
    /// `shard` selects deep glass damage instead of a scratch. Both `duration`
    /// and `bleeding` use game wound units. The caller authorizes the strike
    /// and calculates timers before persisting the returned inventory.
    ///
    /// # Errors
    ///
    /// Rejects unsupported held items, a wounded part, invalid indices or invalid timers.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::Inventory, connected::OnlineId, login::Error};
    /// fn strike(healthy: &Inventory, owner: OnlineId) -> Result<Vec<u8>, Error> {
    ///     let injured = healthy.with_window_wound(2, false, 15.0, 1.8)?;
    ///     assert_eq!(injured.health()[2], 90.0);
    ///     injured.damage_snapshot(owner, 12)
    /// }
    /// ```
    pub fn with_window_wound(
        &self,
        index: usize,
        shard: bool,
        duration: f32,
        bleeding: f32,
    ) -> Result<Self, Error> {
        if !self.exposed_hands() || index >= 4 {
            return Err(Error::Field);
        }
        self.glass_wound(index, shard, duration, bleeding)
    }

    /// Reports whether the survivor wears no shoes. See [Self::with_foot_wound].
    ///
    /// The supported wardrobe has pristine footwear. Socks provide no
    /// protection against loose glass.
    pub fn exposed_feet(&self) -> bool {
        !self
            .worn_items()
            .any(|item| item.record.location == "base:shoes")
    }

    /// Returns whether full unequipped item weights establish a light load below `limit`.
    ///
    /// Supply the current integer carry limit. Bags may modify movement
    /// independently of their weight. Exclude them and unmeasured items.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::character::Inventory;
    /// fn check_capacity(inventory: &Inventory) {
    ///     assert!(!inventory.below_carry_limit(0));
    /// }
    /// ```
    pub fn below_carry_limit(&self, limit: i32) -> bool {
        let Some(mut left) = limit.checked_mul(1000).filter(|n| *n > 0) else {
            return false;
        };
        for item in self.items() {
            if item.is_bag() || item.record.weight == 0 {
                return false;
            }
            left -= i32::from(item.record.weight);
            if left <= 0 {
                return false;
            }
        }
        true
    }

    /// Stages a shard injury on the left (15) or right (16) bare foot at `index`.
    ///
    /// The tick must authorize a new contact on committed glass and choose
    /// the `duration` and `bleeding` timers in game wound units.
    ///
    /// # Errors
    ///
    /// Rejects footwear, other body parts, existing damage or invalid timers.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::Inventory, login::Error};
    /// fn step(barefoot: &Inventory) -> Result<Inventory, Error> {
    ///     let injured = barefoot.with_foot_wound(15, 16.0, 3.8)?;
    ///     assert_eq!(injured.health()[15], 100.0);
    ///     assert!(injured.body_parts()[15].stitches[0]);
    ///     Ok(injured)
    /// }
    /// ```
    pub fn with_foot_wound(
        &self,
        index: usize,
        duration: f32,
        bleeding: f32,
    ) -> Result<Self, Error> {
        if !self.exposed_feet() || !matches!(index, 15 | 16) {
            return Err(Error::Field);
        }
        self.glass_wound(index, true, duration, bleeding)
    }

    /// Applies a `shard` or scratch at authorized `index` for `duration` and `bleeding`.
    ///
    /// # Errors
    ///
    /// Rejects an existing wound, impossible timers or malformed saved data.
    fn glass_wound(
        &self,
        index: usize,
        shard: bool,
        duration: f32,
        bleeding: f32,
    ) -> Result<Self, Error> {
        if !self.body_parts().get(index).is_some_and(Part::unwounded) {
            return Err(Error::Field);
        }
        let mut staged = self.clone();
        let body = &mut Arc::make_mut(&mut staged.original).body;
        let part = body.parts.get_mut(index).ok_or(Error::Index)?;
        if index < 4 {
            part.health -= 10.0;
        }
        part.injuries[2] = !shard;
        part.conditions[0] = true;
        part.conditions[1] = shard;
        part.stitches[0] = shard;
        part.symptoms[3] = bleeding;
        if shard {
            part.symptoms[6] = duration;
        } else {
            part.symptoms[2] = duration;
        }
        let saved = body
            .before
            .get_mut(body.damage.clone())
            .ok_or(Error::Length)?;
        part.replace(index, saved).map_err(|_| Error::Field)?;
        Ok(staged)
    }

    /// Encodes the private body snapshot for `owner` with carry limit `max_weight`.
    ///
    /// Assumes no corpse exposure. See [Self::with_window_wound].
    ///
    /// # Errors
    ///
    /// Rejects invalid owner IDs, negative carry limits or malformed body data.
    pub fn damage_snapshot(&self, owner: OnlineId, max_weight: i32) -> Result<Vec<u8>, Error> {
        let body = &self.original.body;
        let saved = body.before.get(body.damage.clone()).ok_or(Error::Length)?;
        let damage = Damage::saved(saved, max_weight).map_err(|_| Error::Field)?;
        Snapshot {
            player: owner,
            state: State::Damage(Box::new(damage)),
        }
        .encode()
        .map_err(|_| Error::Field)
    }
}
