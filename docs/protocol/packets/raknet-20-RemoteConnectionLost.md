# Remote connection lost

[Packet index](README.md#message-coverage) | RakNet ID `0x20`

## Build 42.23.0 binding

`RakNetPeerInterface` names event 32. In `UdpEngine.decode`, the native
receive buffer starts with byte `0x20` and an unsigned byte indexing
the local 256-entry connection array. Both roles log the loss. On a
client, `GameClient.addDisconnectPacket` queues the ID. When
`GameClient.update` drains that queue, ID 32 triggers `OnConnectFailed`
with the translated `UI_OnConnectFailed_ConnectionLost` message. The
handler sends no reply and does not remove a connection by index.

[RemoteNotice](../../../crates/protocol/src/reference/remote.rs) reads
only the consumed prefix and borrows the remainder separately. Its offline
writer changes exactly the first two bytes of a caller-supplied buffer.
The client effect describes the deferred notification without invoking it. The
[synthetic tests](../../../crates/protocol/tests/reference_remote.rs)
exercise the binding boundary and verify rejection by both wire decoders.

**UNVERIFIED** on UDP. The native implementation may synthesize the event
or transform a network message. Its network sender, layout, suffix and
delivery are unknown. `RakNetPeerInterface.Receive` calls `nativeGetData`.
The [multi-peer experiments](README.md#multi-peer-transport-and-voice)
did not observe this ID. This prefix is never sent as a control packet.
