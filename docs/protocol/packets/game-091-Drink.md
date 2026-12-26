# Drink

[Packet index](README.md#game-packets) · Game ID 91 · `86 00 5b` · **Client to server**

## Source-derived layout

The client reports drinking. The server resolves the connection slot and reduces thirst by the
amount. This message does not identify a source item.

Fields after the three-byte envelope are big-endian.

i8 local player index and f32 amount in thirst-stat units.

Build 42.23.0 sources include `PacketTypes.PacketType.Drink`, `GameServer.receiveDrink`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Resource authority

`GameClient.drink` writes this legacy report. A current gameplay caller
is **UNVERIFIED**. `IsoGameCharacter.autoDrink` returns immediately on
the multiplayer client. On the authoritative side it checks drinking
options, character state, thirst above 0.1 and a suitable root water
source. It then consumes up to twice the thirst in fluid units and
updates the [item fields](game-149-SyncItemFields.md).

The observed [direct tap request](game-122-NetTimedAction.md) instead uses
`ISTakeWaterAction`. Its server animation events and completion move
measured fluid from a stationary object to a temporary container for
`DrinkFluid`. Neither the ID 91 amount nor the client taint flag establishes
available water, safety, reach, a source identity or an authorized
withdrawal. Ruzoid has no supported consumable water supply in this
path and does not apply the amount to an admitted player.

`GameServer.receiveDrink` uses only the local slot and a supplied float.
The reader has no action reference or item identity to connect the amount
to a particular withdrawal. No captured 91 accompanies the reviewed tap
request. Ruzoid keeps that [timed refusal](game-122-NetTimedAction.md#drinking-appliances-and-plowing)
separate. No item or stat action is dispatched for a bare 91.
