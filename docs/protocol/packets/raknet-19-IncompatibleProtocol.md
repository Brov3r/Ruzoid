# Incompatible protocol

[Packet index](README.md) · RakNet offline ID 0x19 · `19` · **Server → client**

Reject a probe using an incompatible RakNet protocol version.

The native server answered an incompatible [Open connection request 1](raknet-05-OpenConnectionRequest1.md) with this
refusal. The client receives the transport protocol byte before the
marker. The game build string appears separately in [Login](game-001-Login.md).

The 26-byte offline payload contains `19`, the expected protocol byte `06`,
the 16-byte offline marker
and the eight-byte server GUID. The `incompatible.bin` fixture preserves the
native response layout with a replacement GUID.

[Fixture tests](../../../crates/protocol/tests/reliability.rs) · [Transport evidence](README.md#reference-experiments)
