# Remote disconnection

[Packet index](README.md#message-coverage) | RakNet ID `0x1f`

## Build 42.23.0 binding

`RakNetPeerInterface` names event 31. In `UdpEngine.decode`, the native
receive buffer starts with byte `0x1f` and an unsigned byte indexing
the local connection array. The consumer logs a remote disconnect.
There is no reply in that branch.

[RemoteNotice](../../../crates/protocol/src/reference/remote.rs) reads
only the consumed prefix and returns the remainder separately. The
[synthetic tests](../../../crates/protocol/tests/reference_remote.rs)
exercise the binding boundary.

**UNVERIFIED** on UDP. The native implementation may synthesize the event
or transform a network message. Its network sender, layout, suffix and
delivery are unknown. This prefix is never sent as a control packet.
