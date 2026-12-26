# ReceiveContainerModData

[Packet index](README.md#game-packets) · Game ID 146 · `86 00 92` · **Both directions**

## Source-derived layout

The sender synchronizes container context. The receiver resolves the container and loads the
table. The server relays the data and the client raises OnContainerUpdate.

Fields after the three-byte envelope are big-endian.

[Container reference](game-127-ReplaceInventoryItemInContainer.md) and a table of parent mod
data.

The ordinary table subset uses an i32 pair count and a u8 type before each key and value. Tags 0
and 1 carry UTF and f64 respectively. Values can also use 2 for a nested table or 3 for bool.
Local bounds are eight levels and 4096 pairs per table. The parser does not run scripts.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.ReceiveContainerModData`,
`ReceiveContainerModDataPacket`, `KahluaTableImpl.save`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Other table shapes and the server-to-client direction remain **UNVERIFIED**.

## Carton label

The stock client sent V2320 after a container rename. The envelope
contains kind 4, i32 X and Y in tiles, i8 floor, i16 object index 2,
i16 compartment 0, i32 pair count 1, tag 0 and UTF key
`cardboardbox_customContainerName`, tag 0 and UTF label.
Ruzoid only accepts that single field on a known standalone carton
in reach with an approved contents view. A stack like V2320 is valid
wire input but lacks the required unambiguous server identity.
Names must have 1–64 UTF-8 bytes with letters, digits, spaces, hyphens
or underscores. The server rebuilds the table without accepting other
keys, notifies authorized viewers and remembers the name by original
carton address until server shutdown. There is no verified rollback
packet for a client's local edit.

## Physical access

The tick checks intervening edges before authorizing a change to a placed carton.
A blocked target cannot be modified. The [access rules](game-134-RequestItemsForContainer.md#physical-access)
use the last approved position. The wire layout is unchanged. Live
client feedback when access is blocked is **UNVERIFIED**.
