# ServerQuit

[Packet index](README.md#game-packets) · Game ID 108 · `86 00 6c` · **Server to client**

## Source-derived layout

The server announces orderly shutdown. The client marks itself disconnected and records a
shutdown reason.

Fields after the three-byte envelope are big-endian.

No payload after the envelope.

Build 42.23.0 sources include `PacketTypes.PacketType.ServerQuit`, `ServerQuitPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Save barrier

`ServerMap.QueuedQuit` saves before broadcasting. `ServerQuitPacket.processClient`
sets the disconnected flag and tells the player that the map and players were
saved. The packet uses reliable unordered delivery. No application reply exists.

On Ctrl+C Ruzoid stops accepting commands and releases world memberships.
Only transports whose primary entry was acknowledged wait for a save notice.
The owner drains submitted actions and queues the last position, time and
survival checkpoint. The database worker must finish the queue without a
checkpoint failure before ID 108 can be sent. A failed checkpoint, including
an individual character error, suppresses the successful-save notice. A
failed action that was rolled back does not become an accepted world change.
A short transport-only grace period waits for acknowledgments before the
ordered disconnect. Delivery and the stock UI at shutdown are **UNVERIFIED**.
