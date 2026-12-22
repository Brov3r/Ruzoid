# BuildAction

[Packet index](README.md#game-packets) · Game ID 123 · `86 00 7b` · **Both directions**

## Source-derived layout

The client requests construction. The server checks the reconstructed item and starts or rejects
the action. Server states 0, 2 and 3 reject, accept or complete it. Clients match the actor and
reference. No script is evaluated by this codec.

Fields after the three-byte envelope are big-endian.

u8 action reference, u8 state and i16 actor. State 2 adds i64 duration in milliseconds. States 0
and 3 end after the actor. A state 1 client request appends f32 tile X, Y, Z, bool north, UTF
sprite and a network table. The supported table contains UTF Type, optional UTF Name and a
nested Arguments table, with i32 counts and tags 1 (string) and 4 (network table). A client may
also send state 0 to cancel.

The Arguments table accepts up to 128 UTF keys, each tagged 1. Supported values carry tag 0
(i32), 1 (UTF), 2 (f64), 3 (ordinary table) or 5 (bool). Game object references are unsupported.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

The ordinary table subset uses an i32 pair count and a u8 type before each key and value. Tags 0
and 1 carry UTF and f64 respectively. Values can also use 2 for a nested table or 3 for bool.
Local bounds are eight levels and 4096 pairs per table. The parser does not run scripts.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.BuildAction`, `BuildActionPacket`,
`Action.write, BuildAction.write, PZNetKahluaTableImpl.save`, `ConnectionPlayer.set`,
`KahluaTableImpl.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
