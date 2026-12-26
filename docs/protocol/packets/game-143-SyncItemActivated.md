# SyncItemActivated

[Packet index](README.md#game-packets) · Game ID 143 · `86 00 8f` · **Both directions**

## Source-derived layout

The client reports an activation change. The server checks the item, applies activation and
relays the result. Recipients can play a sound.

Fields after the three-byte envelope are big-endian.

i16 actor, i32 item ID, bool activated and i32 uses.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

Build 42.23.0 sources include `PacketTypes.PacketType.SyncItemActivated`,
`SyncItemActivatedPacket`, `ConnectionPlayer.set`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Held lights

`LuaManager.syncItemActivated` sends the local player's item on the
client and can address the owning player on the server. Both directions
use Reliable Ordered channel 1. `SyncItemActivatedPacket` checks
`canBeActivated()`. Server processing resolves the root instance by ID
and sends the change to relevant clients including the actor. On the
owner the client can search the inventory. On a remote player it checks
the hands and attached items. A power change plays the associated sound
and the client installs the transmitted integer uses.

The approved `Item.InstanceItem` drainable scripts are `Base.HandTorch`
(Ruzoid registry 1927, weight 0.5) and `Base.Torch` (4535, weight 1.0).
Both retain their instance on depletion. `DrainableComboItem.getMaxUses`
rounds down the reciprocal of the script's use delta. The limits are
166 at 0.006 and 142 at 0.007 respectively. Both inherit the version-253
`InventoryItem.save/load` record. The primary byte is 0x41 with the
i32 use count, or 0x40 with no count when exactly one use remains.
The secondary i32 mask contains initialization and zero wet cooldown
(`0x02002000` and f32 zero), plus bit 1 when activated. This subset has
no attachments, mutable condition or additional entity components.

Ruzoid can place a fully charged, switched-off light in a new storage
slot. The owner must hold the root instance in a hand. A changed
activation with the exact server count is cancellable before the
inventory write. A stale count, cancellation or known write failure
returns the old setting privately. Matching input has no effect.
The tick publishes only committed changes to the owner and nearby
viewers. Switching off precedes transfer or release from the hands.
Other activatable types and script-driven recharge are outside this
subset.

`DrainableComboItem.update` counts changes to ten-minute buckets while
an active light is held. Depletion messages also involve
[149](game-149-SyncItemFields.md) and [136](game-136-ItemStats.md).
`ItemStatsPacket.applyItemStats` truncates a product of the maximum
and the fractional charge. For these two deltas the result can differ
from the integer count in the same packet. Ruzoid does not use this
fraction to grant or remove charge.

Ruzoid tracks the same six game-time intervals per hour on the tick.
At each crossing, a held active instance becomes eligible once, even
when both hands reference it. Busy inventories defer the charge. The
tick rechecks each candidate before a separate cancellable decision.
The commit consumes one integer use. At zero the retained item is
switched off. The owner and nearby peers get a 143 with the resulting
integer count. This server policy uses the item's authoritative clock
and does not accept a reported battery refill. Vetoes and failures
preserve the last committed count.

The same integer projection corrects an inconsistent charge reported
through [136](game-136-ItemStats.md#held-light-reports) by the owner.
Only that player receives the correction. No second switch or charge
decision runs for a read-only comparison.

**UNVERIFIED** on the wire for both flashlight scripts, including how
the stock UI handles rapid changes and depleted cells.
