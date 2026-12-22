# HiddenAuthors

[Packet index](README.md) · Game ID 38 · `86 00 26` · **Both directions**

## Reference layout

A client changes author visibility. The server stores it against the authenticated
account. The server also supplies visibility changes to clients.

Hidden boolean, i8 count from 0 to 127, then one UTF username per entry.

Build 42.23.0 sources include `PacketTypes.PacketType.HiddenAuthors` and
`HiddenAuthorsPacket`. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
