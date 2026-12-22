# Unconnected ping

[Packet index](README.md) · RakNet offline ID 0x01 · `01` · **Client → server**

Probe a server without starting a connected session.

B1 contains 33 bytes. After `01` come an eight-byte echo token, the
16-byte offline marker at offset 9 and eight opaque bytes. The tail
differs from the client GUID in B5. The server answers with [Unconnected pong](raknet-1c-UnconnectedPong.md).
This exchange used a different client UDP port from the subsequent join.
A begins directly with [Open connection request 1](raknet-05-OpenConnectionRequest1.md).

**UNVERIFIED** — the UI trigger, the tail meaning and whether every status query uses this exchange.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments)
