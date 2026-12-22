# LoginQueueDone

[Packet index](README.md) · Game ID 3 · `86 00 03` · **Both directions**

Report elapsed loading time and confirm that the client may leave loading.

The client reports completion after the initial terrain requests and any
[CreatePlayer](game-005-CreatePlayer.md) exchange. The server passes the duration to
`LoginQueue.receiveLoginQueueDone` and replies under the same ID.
The client calls `GameLoadingState.Done` on receipt.

A680 and B575 send `86 00 03` with an i64 elapsed loading time in
milliseconds. A682 and B576 acknowledge with the same prefix and zero
i64. These are ordered channel-zero records. `LoginQueueDonePacket`
moves the client out of loading. The next client batch contains
[PlayerConnect and three companion messages](game-006-PlayerConnect.md).
The [local player reply](game-007-ConnectedPlayer.md) assigns the online ID.

**UNVERIFIED** — the effect of a nonzero server value. Both reference
acknowledgements carried zero.

[Fixture tests](../../../crates/protocol/tests/terrain.rs) · [Reference joins](README.md#evidence-and-units)
