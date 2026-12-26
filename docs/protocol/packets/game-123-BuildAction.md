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

## Private refusal

`BuildActionPacket.processServer` changes the state to Reject before writing
the answer. `BuildAction.write` includes the sprite and table only for a
request. The server reply therefore contains exactly seven bytes including
the envelope. The payload is the original u8 reference, u8 state 0 and
the requester's i16 online ID. Delivery is reliable ordered on channel 1.
`BuildActionPacket.processClient` calls `ActionManager.setStateFromPacket`,
which matches the player and reference. `ActionManager.isRejected` then
reports rejection. The receiver needs no duration or building data.

Ruzoid validates the entire supported request for local slot zero and
replies only to the same admitted session. The action reference shares the
timed counter with [122](game-122-NetTimedAction.md) and
[124](game-124-FishingAction.md). Busy inventory or window actions,
replays, client cancellations and malformed input receive no refusal.
Only a queued reply consumes the reference. No script runs, no materials
are removed and no world or inventory event starts. The refusal is
source-derived. Its live UI effect remains **UNVERIFIED**.
