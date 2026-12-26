# MetaData

[Packet index](README.md#two-player-observations) · Game ID 110 · `86 00 6e` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 2 | 19 | 1 | R | 449 | 3762 |
| N | Server | 1 | 19 | 1 | R | 4127 | 4127 |

Reference: `PacketTypes.PacketType.MetaData` and `MetaDataPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Load world metadata on connection. Four i32 counts frame saved safehouses, non-PvP zones, factions and designation zones in that order. The 19-byte samples have room for the four empty counts only. The client initializes the corresponding registries.

M449, M3762 and N4127 each have four verified zero counts.
`MetaDataPacket` initializes the faction list on the recipient. The empty
form is only appropriate for a world without registered groups or zones.

**UNVERIFIED** — nonempty nested metadata and later registry reconciliation.

Ruzoid publishes the empty snapshot reliably at admission only while
there are no committed or pending factions. The other three registries
are absent from the current world owner. Existing groups instead use
the dedicated [faction snapshot](game-253-FactionSync.md). The client
does not acknowledge the registry at application level.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
