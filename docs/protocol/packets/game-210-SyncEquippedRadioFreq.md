# SyncEquippedRadioFreq

[Packet index](README.md) · Game ID 210 · `86 00 d2` · **Both directions**

Report the frequencies of radios equipped by the local survivor.

In A689/B580, `GameClient.sendEquippedRadioFreq` accompanies [PlayerConnect](game-006-PlayerConnect.md).
The reliable unordered body is eight bytes including the header, a u8
slot (0) and an i32 frequency count (0). The tested variant needs no list storage.

In the reference, `GameServer.receiveSyncEquippedRadioFreq` reads one i32
per frequency. It ignores an absent player and can forward the count and
list to other clients with an i16 OnlineID in place of the local slot.
`GameClient.receiveSyncEquippedRadioFreq` replaces that player's list,
so a zero count clears previous entries.

M3751 → M3761 and N4118 → N4126 confirm the relay with a zero count.
The server envelope is nine bytes and starts with the remote i16 OnlineID
after the three-byte header. Both directions use reliable unordered delivery.
See the [relay fixture](../../../crates/protocol/tests/social.rs).

**UNVERIFIED** — nonempty lists and frequency units.

[Fixture tests](../../../crates/protocol/tests/connect.rs) · [Reference joins](README.md#evidence-and-units)
