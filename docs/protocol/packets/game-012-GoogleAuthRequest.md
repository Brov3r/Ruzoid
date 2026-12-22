# GoogleAuthRequest

[Packet index](README.md) · Game ID 12 · `86 00 0c` · **Server → client**

## Reference layout

The server prompts a loading client to request a second-factor code from the user. The
client raises its authentication prompt.

No payload. See [GoogleAuth](game-011-GoogleAuth.md) for the response.

Build 42.23.0 sources include `PacketTypes.PacketType.GoogleAuthRequest` and
`GoogleAuthRequestPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
