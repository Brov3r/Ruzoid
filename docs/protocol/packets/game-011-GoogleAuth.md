# GoogleAuth

[Packet index](README.md) · Game ID 11 · `86 00 0b` · **Client → server**

## Reference layout

The client answers a second-factor challenge. The server verifies the pair before
continuing or refusing admission.

UTF account name followed by UTF code. Never log either field.

A failed check produces [AccessDenied](game-102-AccessDenied.md) and disconnects.
A successful check clears the pending challenge and resumes admission.

Build 42.23.0 sources include `PacketTypes.PacketType.GoogleAuth` and
`GoogleAuthPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
