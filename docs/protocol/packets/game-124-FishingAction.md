# FishingAction

[Packet index](README.md#game-packets) · Game ID 124 · `86 00 7c` · **Both directions**

## Source-derived layout

The client requests fishing. The server checks whether fishing can start and sends an
acceptance, rejection or later status. The client updates the pending action and dispatches
bobber changes.

Fields after the three-byte envelope are big-endian.

u8 action reference, u8 state, i16 actor and i64 duration in milliseconds only for state 2. A u8
mask follows. Bit 0 adds i32 rod instance and three f32 tile coordinates. Bit 1 indicates stop.
Bit 2 selects a fish update, supported only for a server bool false (absent fish). Bit 3 adds
i32 catch-started 0 or 1. Bits 4 and 5 signal bobber creation and destruction. A client may also
send state 0 to cancel.

An actor identifies a local slot (0–3) from the client or an OnlineID (0–1023) from the server.

Build 42.23.0 sources include `PacketTypes.PacketType.FishingAction`, `FishingActionPacket`,
`Action.write, FishingAction.write and saveFish`, `ConnectionPlayer.set`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Private refusal

`ActionManager.createFishingAction` starts with
`FishingAction.setStartFishing` and mask 1. `FishingActionPacket.processServer`
changes the state to Reject on failure. `FishingAction.write` retains the
mask and the rod and position fields regardless of state. The resulting
24-byte envelope carries the same u8 reference, u8 state 0, i16 requester
online ID, mask 1, the original i32 rod ID and three f32 tile coordinates.
Delivery is reliable ordered on channel 1.

`FishingActionPacket.processClient` calls `ActionManager.setStateFromPacket`
for the matching player and reference, making the rejection visible to
`ActionManager.isRejected`. Mask 1 triggers no fish or bobber update.
The Ruzoid handler accepts only this exact start shape from local slot
zero under the same [session and replay checks](game-123-BuildAction.md#private-refusal).
It sends no response for cancellation or other masks, starts no gameplay
event and grants no item. The refusal and its live UI effect remain
**UNVERIFIED** on the wire.
