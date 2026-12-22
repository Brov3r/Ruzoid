# Already connected

[Packet index](README.md) · RakNet offline ID 0x12 · `12` · **Server → client**

Reject reuse of an already connected client GUID.

The native server returned this response when a peer reused a connected
GUID. The new attempt receives a refusal instead of another acceptance.
A repeat for a pending peer could still receive [Open connection reply 2](raknet-08-OpenConnectionReply2.md).

The 25-byte offline payload contains `12`, the 16-byte offline marker
and the eight-byte server GUID. The `already.bin` fixture preserves the
native response layout with a replacement GUID.

[Fixture tests](../../../crates/protocol/tests/reliability.rs) · [Transport evidence](README.md#reference-experiments)
