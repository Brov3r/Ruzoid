# PlayerEmptyShot

[Packet index](README.md) | Game ID 174 | `86 00 ae`

## Build 42.23.0 reference layout

Both directions. ConnectionPlayer i16 identifies the shooter. The receiver resolves the player for an empty shot, without transferring ammunition.

Source: `PacketTypes.PacketType.PlayerEmptyShot` and `PlayerEmptyShotPacket` (write and parse).

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.

## Ranged attack requirement

`CombatManager` sends this unreliable message for a local ranged attack
with a weapon and zero current ammunition. The client sends an i16 local
slot. `PlayerEmptyShotPacket.processServer` relays the resolved player's
i16 OnlineID to relevant peers except the sender. A receiving peer starts
the attack animation only when its resolved attack weapon is an aimed
firearm. The report names neither an instance nor an ammunition count.
The [admitted bare-hand miss](game-152-PlayerHit.md#solo-shove-miss)
and an empty primary hand cannot establish a dry firearm. Ruzoid
therefore has no authenticated empty-shot action to relay.
