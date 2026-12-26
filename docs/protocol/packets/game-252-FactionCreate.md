# FactionCreate

[Packet index](README.md#two-player-observations) · Game ID 252 · `86 00 fc` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 20 | 1 | R | 35968 | 35968 |

Reference: `PacketTypes.PacketType.FactionCreate` and `FactionCreatePacket`. Observed sizes are samples, not protocol limits.

## Creating a faction

N35968 contains a title and an owner account, each UTF-8 with an i16
byte length, 20 bytes in total. `FactionCreatePacket` requires a title
of three through fifteen UTF-16 code units. The server must check the
sender's identity, title availability, eligibility and current membership.

N35975–35976 contain the initial [snapshot](game-253-FactionSync.md).
The owner also receives [PlayerJoinChat](game-270-PlayerJoinChat.md)
and [AddChatTab](game-275-AddChatTab.md) in N35975.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)

V1557, V1567 and V1624 are three attempts by the same client. Ruzoid
checks the exact authenticated owner, a live primary character, a bounded
plain title and uniqueness by account and case-folded title within this
world. The local policy permits creation from day zero. A pending creation
also reserves the owner and title. Only committed factions are published.
No failure notification has been verified. See `Faction.canCreateFaction`.

A player with an accepted or pending [membership](game-246-FactionAccept.md)
cannot simultaneously found another faction in the same reset.
