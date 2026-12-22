# GoogleAuthKey

[Packet index](README.md) · Game ID 10 · `86 00 0a` · **Both directions**

## Reference layout

The client submits enrollment data during login. The server checks version and account
data. Its reply triggers the client's QR notification.

Client fields are UTF username, credential, key and client version, then i32 auth type.
Server replies contain one UTF message. Treat both directions as sensitive.

After successful account verification, the server can register an absent key. It sends a
status message and disconnects. Admission failures may instead use
[AccessDenied](game-102-AccessDenied.md).

Build 42.23.0 sources include `PacketTypes.PacketType.GoogleAuthKey` and
`GoogleAuthKeyPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
