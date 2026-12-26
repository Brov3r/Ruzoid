# PlayerDropHeldItems

[Packet index](README.md) · Game ID 33 · `86 00 21` · **Client → server**

## Reference layout

A client drops or throws held items. The server selects the held item using the flags
and invokes the corresponding action.

i16 player, i32 X/Y and i8 Z in tiles, then u8 flags. Values 1, 2 and 3 select primary,
secondary and both hands. Value 5 throws the primary item and appends the target i32 X/Y
and i8 Z.

A connection player is a local slot in a client report and an online ID in a server
update. See `ConnectionPlayer` and `Player`.

After processing this request the server sends [Equip](game-019-Equip.md)
to relevant clients.

Build 42.23.0 sources include `PacketTypes.PacketType.PlayerDropHeldItems` and
`PlayerDropHeldItemsPacket`, with PlayerDropHeldItemsPacket.Flags and OrdinalByteFlag.
Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.

## Single held item

`IsoGameCharacter.tryPerformDropHeldItem` sends the current hand report
before the local hand is cleared. `onDroppedHandItem` then sends a
reliable ordered request on channel 1 for the selected slot. There is
no inventory instance ID or transaction reference in this 15-byte form.
The actor's current hand determines the instance. One two-handed item
is removed once, even when both slots refer to it.

`PlayerDropHeldItemsPacket.processServer` delegates non-throws to
`IsoGameCharacter.dropHeldItemsServer`. This resolves a solid square
at or below the requested floor. `onDroppedHandItemServer` removes the
item and calls `GameServer.sendRemoveItemFromContainer` for the owner.
`performDropItemOnSquare` inserts the same instance into the world.
The final hand projection goes to relevant players.

Ruzoid accepts local slot zero, the exact approved ground-level tile
and one unique owned, unworn root instance selected by flags 1, 2 or 3.
It uses the center of the tile and the existing floor placement limits.
The local floor model does not search downward. Two different selected
items, throwing and overlapping inventory or timed window work cannot
start a drop. The client can report the hands separately. Ruzoid stages
one drop per session at a time.

The tick validates the selection before one immutable policy decision
and checks the held identity and tile again before submitting the
inventory and floor change to SQLite. Only a commit releases the private
[removal](game-126-RemoveInventoryItemFromContainer.md), the
[floor placement](game-129-AddItemToMap.md) and updated
[hands](game-019-Equip.md). A veto or known rollback corrects the
owner's hands. There is no ID 120 or 122 acceptance, completion or
cancellation. A transport retry is filtered by RakNet. A second request
cannot remove an already released instance.

**UNVERIFIED** on the wire for this specific sequence, simultaneous
independent drops, and client reconciliation after rejection. A fresh
request after re-equipping has no application-level replay identifier.
