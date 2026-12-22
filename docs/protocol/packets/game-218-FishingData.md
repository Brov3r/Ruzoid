# FishingData

[Packet index](README.md) · Game ID 218 · `86 00 da` · **Both directions**

Initialize fishing seeds and the lists of disabled and baited points.

After the indoor region request, the client sends the header alone.
The server replies with the same ordinal. Both use reliable unordered delivery.

| Exchange | A | B | Request bytes |
| --- | --- | --- | --- |
| FishingData | 369 → 371 | 295 → 297 | `86 00 da` |

`FishSchoolManager.setFishingData` and `receiveFishingData` exchange
i32 fish seed, i32 trash seed, i32 disabled point count and i32 chum
point count. Both 19-byte responses have empty point lists. The game
chooses each seed below 100000. Ruzoid derives both deterministically
from the world's reset ID. Active fishing simulation is outside this stage.

The client clears both lists before loading their entries. The reference
reader consumes the disabled keys (i64) immediately after their count,
then the chum count and its i64 key and i32 value pairs. A371 retains
only non-identifying seeds in the fixture. **UNVERIFIED** — nonempty
point lists on the wire and the meaning of the extra chum value.

[Fixture tests](../../../crates/protocol/tests/loading.rs) · [Reference joins](README.md#evidence-and-units)
