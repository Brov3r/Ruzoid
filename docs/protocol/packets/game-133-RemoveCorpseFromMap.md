# RemoveCorpseFromMap

[Packet index](README.md#game-packets) · Game ID 133 · `86 00 85` · **Both directions**

## Source-derived layout

A client requests removal. The server checks authorization, removes the body and relays to
relevant clients. A recipient can defer removal if it has the character but no body yet.

Fields after the three-byte envelope are big-endian.

i16 corpse ID and u8 type 4, followed by i16 character ID and u8 character type (0 unknown, 1
player, 2 zombie, 3 animal).

Build 42.23.0 sources include `PacketTypes.PacketType.RemoveCorpseFromMap`,
`RemoveCorpseFromMapPacket`, `ObjectIDShort.save and CharacterID.write`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
