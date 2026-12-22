# Server full

[Packet index](README.md) · RakNet offline ID 0x14 · `14` · **Server → client**

Refuse a new transport when the server has no free peer slots.

The native server returned this refusal when capacity was exhausted.
The third peer also received it in the two-slot Ruzoid experiment.
This precedes the separate game slot check in [Login](game-001-Login.md).

The 25-byte offline payload contains `14`, the 16-byte offline marker
and the eight-byte server GUID. The `full.bin` fixture preserves the
native response layout with a replacement GUID.

[Fixture tests](../../../crates/protocol/tests/reliability.rs) · [Transport evidence](README.md#reference-experiments)
