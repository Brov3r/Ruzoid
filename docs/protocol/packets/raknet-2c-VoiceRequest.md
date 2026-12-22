# Voice request

[Packet index](README.md) · RakNet connected ID 0x2c · `2c` · **Client → server**

Request a voice channel during connection setup.

A8/B11 contain a five-byte ordered body at UDP offset 118, between
[New incoming connection](raknet-13-NewIncomingConnection.md) and [Login](game-001-Login.md). The four bytes after `2c` are opaque.
The first server [Voice reply](raknet-2d-VoiceReply.md) appears in A19/B21. The multi-peer
experiment also observed requests with voice disabled.

**UNVERIFIED** — the meaning of the four bytes. The sanitized fixture zeroes them.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments)
