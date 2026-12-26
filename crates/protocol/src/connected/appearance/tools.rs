//! Intact, unattached construction tools in version-253 inventory records.
//!
//! The instance owner selects a single approved script. Stat overrides,
//! weapon parts, damage and custom attributes cannot enter a saved tool.

use super::{Clothing, Error, Hand, Inventory, ItemId, OnlineId, Writer};
use crate::equipment::Equip;

/// One verified HandWeapon script usable by the building system.
///
/// See [Clothing::construction_tool] for the ownership-independent lookup.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConstructionTool {
    /// One-handed hammer with a separate pristine head.
    Hammer,
    /// A pry tool usable with one hand or two.
    Crowbar,
    /// A single wooden plank, including its improvised weapon fields.
    Plank,
    /// Heavy demolition hammer requiring both hands.
    Sledgehammer,
    /// Alternate demolition hammer with the same hand requirements.
    Sledgehammer2,
}

/// The five nonwearable script keys outside the simple-supply codec.
pub(super) const KEYS: [&str; 5] = [
    "Hammer",
    "Crowbar",
    "Plank",
    "Sledgehammer",
    "Sledgehammer2",
];

/// Closed set of mechanics checked against the embedded script dictionary at startup.
impl ConstructionTool {
    /// Returns the reviewed type for short script `key`.
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "Hammer" => Self::Hammer,
            "Crowbar" => Self::Crowbar,
            "Plank" => Self::Plank,
            "Sledgehammer" => Self::Sledgehammer,
            "Sledgehammer2" => Self::Sledgehammer2,
            _ => return None,
        })
    }

    /// Returns the weight in thousandths and four script floats.
    ///
    /// The floats are maximum range, minimum and maximum damage, and minimum angle.
    pub(super) fn profile(self) -> (u16, [f32; 4]) {
        match self {
            Self::Hammer => (1500, [1.1, 0.5, 1.0, 0.67]),
            Self::Crowbar => (2000, [1.25, 0.6, 1.15, 0.75]),
            Self::Plank => (3000, [1.3, 0.4, 0.6, 0.75]),
            Self::Sledgehammer | Self::Sledgehammer2 => (6000, [1.35, 2.0, 3.0, 0.8]),
        }
    }

    /// Checks the requested occupancy `hand` for this tool.
    pub(super) fn permits(self, hand: Hand) -> bool {
        match self {
            Self::Hammer => hand != Hand::Both,
            Self::Sledgehammer | Self::Sledgehammer2 => hand == Hand::Both,
            Self::Crowbar | Self::Plank => true,
        }
    }

    /// Writes the item and weapon fields for this pristine tool and short `key`.
    ///
    /// # Errors
    ///
    /// Rejects inconsistent script names and lengths outside the save format.
    pub(super) fn fields(self, key: &str) -> Result<Vec<u8>, Error> {
        if Self::from_key(key) != Some(self) {
            return Err(Error::Field);
        }
        let head = matches!(
            self,
            Self::Hammer | Self::Sledgehammer | Self::Sledgehammer2
        );
        let mut out = Writer(Vec::with_capacity(if head { 88 } else { 40 }));
        out.0.push(0x40);
        out.int(if head { 0x0600_2000 } else { 0x0200_2000 });
        out.int(0); // Zero wet cooldown.
        if head {
            out.0.push(2);
            out.int(15); // Attributes component, with two integer entries.
            out.0.extend([0, 1, 8, 0, 2, 1]);
            out.int(10); // Full head condition.
            out.0.push(4);
            out.int(0); // No head repairs.
            let script = format!("Base.{key}");
            out.int(i32::try_from(script.len() + 6).map_err(|_| Error::Length)?);
            out.0.extend([0, 9, 1, 1]); // Item script component with full type.
            out.utf(&script)?;
        }
        let [range, minimum, maximum, angle] = self.profile().1;
        out.int(if minimum == 0.4 {
            0x0180_0211
        } else {
            0x0180_0219
        });
        out.0.extend(range.to_be_bytes());
        if minimum != 0.4 {
            out.0.extend(minimum.to_be_bytes());
        }
        out.0.extend(maximum.to_be_bytes());
        out.0.extend(angle.to_be_bytes());
        out.0.extend([0; 8]); // Both script sight ranges are zero.
        Ok(out.0)
    }
}

/// Resolves only records already admitted by the version-253 parser.
impl Clothing {
    /// Returns the approved construction tool or none for other items.
    ///
    /// This does not establish possession or whether the tool is in a hand.
    ///
    /// # Examples
    ///
    /// ```
    /// use protocol::{character::{Clothing, ConstructionTool, Definitions}, equipment::ItemId};
    /// let mut defs = Definitions::default();
    /// defs.clothing.insert("Plank".into(), (77, String::new(), String::new()));
    /// let item = Clothing::loot(ItemId(305), "Plank", &defs)?;
    /// assert_eq!(item.construction_tool(), Some(ConstructionTool::Plank));
    /// # Ok::<(),protocol::login::Error>(())
    /// ```
    pub fn construction_tool(&self) -> Option<ConstructionTool> {
        ConstructionTool::from_key(self.record.kind.strip_prefix("Base.")?)
    }
}

/// Validates hand requests in the context of existing root ownership.
impl Inventory {
    /// Decodes a timed hand selection in `body` for the authenticated `player`.
    ///
    /// A primary flag together with a two-hand request requires an owned
    /// two-handed tool. No inventory state changes. See [Self::equip].
    ///
    /// # Errors
    ///
    /// Rejects malformed requests, a different actor, unknown root IDs
    /// and incompatible hand choices.
    pub fn equip_request(&self, body: &[u8], player: OnlineId) -> Result<Equip, Error> {
        let request = Equip::for_owner(body, player, |id| {
            self.get(id)
                .and_then(Clothing::construction_tool)
                .is_some_and(|tool| tool.permits(Hand::Both))
        })
        .map_err(|_| Error::Field)?;
        let item = self.get(request.item).ok_or(Error::Index)?;
        if item
            .construction_tool()
            .is_some_and(|tool| !tool.permits(request.hand))
        {
            return Err(Error::Field);
        }
        Ok(request)
    }

    /// Returns the primary weapon identity expected in the ID 18 suffix.
    pub(super) fn primary_tool(&self) -> Option<ItemId> {
        self.hands[0].filter(|&id| self.get(id).and_then(Clothing::construction_tool).is_some())
    }
}
