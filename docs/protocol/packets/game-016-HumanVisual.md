# HumanVisual

[Packet index](README.md#two-player-observations) · Game ID 16 · `86 00 10` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 1 | 97 | 1 | R | 1878 | 1878 |
| M | Server | 19 | 94 | 1 | R | 1378 | 7100 |
| N | Client | 6 | 97 | 1 | R | 10125 | 30243 |
| N | Server | 8 | 96–97 | 2 | R | 10130 | 30253 |

Reference: `PacketTypes.PacketType.HumanVisual` and `HumanVisualPacket`. Observed sizes are samples, not protocol limits.

## Character appearance

In N10125 the client sends its current version-253 HumanVisual. N10136
contains a 97-byte server form. N10130 contains a 96-byte form. The
first field after the envelope is a big-endian i16 ConnectionPlayer.
The client sends local slot zero and the server sends the subject's
OnlineID. The appearance follows without a length or version prefix.

The same [appearance reader](game-005-CreatePlayer.md) applies here.
A mask selects optional RGB triples, then three texture and hair bytes
precede optional model strings. Blood, dirt and holes each carry a byte
count and 18 entries in these captures. A zero body-visual count precedes
the non-attached hair string and the natural hair and beard color mask.
`HumanVisual.save` and `HumanVisualPacket` agree on these boundaries.
Ruzoid validates this representation independently of the sender's
authority to change it.

`HumanVisualPacket.parse` resolves the player before loading the visual.
The stock server forwards it to other clients and the receiving client
requests a model reset for the next frame. N10124–10127 also contain
[clothing](game-017-SyncClothing.md) and [surface details](game-018-SyncVisuals.md).
The reliable unordered human appearance is independent of those ordered
lists. It identifies neither an inventory instance nor a timed operation.

## Server authority

After world entry Ruzoid accepts a refresh only for primary slot zero.
The entire visual must match the saved version-253 HumanVisual, excluding
the preceding descriptor and following clothing list. A matching request
can trigger a reliable refresh with the authenticated OnlineID for current
observers. The sender receives no echo. A different visual, malformed body
or expired session produces no broadcast or save. This restricts the
reference server's relay to appearances already authorized by the server.

**UNVERIFIED** — live refresh on Ruzoid, nested body visuals on this message
and modded appearances.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
