# Unconnected pong

[Packet index](README.md) · RakNet offline ID 0x1c · `1c` · **Server → client**

Correlate an offline probe with the responding server.

B2 arrived 0.246 ms after [B1](raknet-01-UnconnectedPing.md). The 33-byte reply contains
`1c`, the eight echoed bytes, the eight-byte server GUID also seen in B4,
then the 16-byte offline marker at offset 17. No status string follows.
The client can match the response to B1. B3 starts a separate join
about 450 ms after B1.

**UNVERIFIED** — how the client displays this result or handles other status payloads.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments)
