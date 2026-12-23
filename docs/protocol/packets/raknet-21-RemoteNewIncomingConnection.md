# Remote incoming connection

[Packet index](README.md#message-coverage) | RakNet ID `0x21`

## Build 42.23.0 binding

`RakNetPeerInterface` names event 33. In `UdpEngine.decode`, the native
receive buffer starts with byte `0x21` and an unsigned byte indexing
the local 256-entry connection array. Both roles log the new remote peer.
The branch sends no reply, queues no client failure and does not add a
connection. Peer admission has a separate handler for
[ID `0x13`](raknet-13-NewIncomingConnection.md).

[RemoteNotice](../../../crates/protocol/src/reference/remote.rs) reads
only the consumed prefix and borrows the remainder separately. Its offline
writer changes exactly the first two bytes of a caller-supplied buffer,
preserving all other bytes without inferring their meaning. The
[synthetic tests](../../../crates/protocol/tests/reference_remote.rs)
exercise the binding boundary and verify rejection by both wire decoders.

**UNVERIFIED** on UDP. The native implementation may synthesize the event
or transform a network message. Its network sender, layout, suffix and
delivery are unknown. `RakNetPeerInterface.Receive` calls `nativeGetData`.
The [multi-peer experiments](README.md#multi-peer-transport-and-voice)
did not observe this ID. This prefix is never sent as a control packet.
