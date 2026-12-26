# WorldMap

[Packet index](README.md#game-packets) · Game ID 119 · `86 00 77` · **Both directions**

## Source-derived layout

The map UI sends a request after a shared annotation changes. The first
field after the envelope is a u8 command. Fields are big-endian. Strings
use a nonnegative i16 UTF-8 byte length. Client requests use reliable
delivery per `PacketTypes.PacketType.WorldMap`. The client distribution's
`WorldMapServer.sendPacket` calls `UdpConnection.endPacketImmediate`, which
selects reliable ordered delivery on channel zero for broadcasts.

| Command | Client to server | Server to client |
| --- | --- | --- |
| 3, publish | u8 zero fonts, network metadata with ID zero, u8 type 1, texture record | Same fields with a newly assigned positive i32 ID |
| 4, remove | i32 shared ID | i32 removed ID |
| 5, edit | u8 zero fonts, i32 existing ID, texture record | u8 zero fonts, i32 existing ID, network metadata repeating that ID, texture record |
| 6, make private | i32 shared ID | i32 withdrawn ID |

## Public texture records

`ISWorldMapSharing` invokes `WorldMapSymbolsV2.setSharing`. Choosing
everyone clears faction, safehouse and recipient restrictions. The network
metadata contains an i32 ID, author username and u8 visibility bits. Only
the exact value 1 (everyone) is accepted. Bits 2, 4 and 8 concern faction,
safehouse and a list of players. Restricted audiences must never fall back
to a public broadcast. Private-to-public sharing starts with default ID zero.

`SymbolSaveData` produces no font names for a texture. `ByteBufferWriter.putEnum`
writes the ordinal of `WorldMapSymbols.WorldMapSymbolType.Texture`.
The following fields come from `WorldMapBaseSymbol.save/load` and
`WorldMapTextureSymbol.save/load` at world version 253, symbol version 2.

| Type | Meaning |
| --- | --- |
| 2 × f32 | Absolute X and Y in world tiles |
| 2 × f32 | Normalized X and Y anchor within the image |
| 2 × f32 | Display scale factor and rotation in degrees |
| 4 × u8 | Red, green, blue and opacity |
| u8 | Collision layout flag, zero or one |
| u8 | Perspective bit 1, zoom scaling bit 2, minimum zoom bit 4, maximum zoom bit 8 |
| optional f32, optional f32 | Minimum then maximum zoom if their bits are present, otherwise 0 and 24 |
| UTF | Client texture identifier registered by `MapSymbolDefinitions` |

In Build 42.23.0 `WorldMapClient.sendAddSymbol` removes the local private
copy after sending. Its receive methods insert the public copy by ID or
refresh the selected map layout after a modification. The command 5
request omits both metadata and type. Server replies include authoritative
metadata and retain the original type. `WorldMapClient.receiveRequestData`
must precede these updates. The client retains arriving additions in its
ID index until `worldMapLoaded` if necessary.

## Shared symbol permissions

`WorldMapServer.receiveRemoveSymbol` and `receiveSetPrivateSymbol`
first resolve the existing symbol by ID and check `canClientModify`
against its stored network metadata. A missing symbol or failed check
produces no mutation and no reply. For a successful change both commands
remove the server's shared record. `WorldMapClient.receiveSetPrivateSymbol`
retains a local author's copy and removes the symbol from other loaded
maps. These permissions are independent of [player marker visibility](game-118-WorldMapPlayerPosition.md#map-privacy).

## Ruzoid limits and recovery

The tick accepts only the 91 named Build 42.23.0 public textures.
The Ruzoid policy limits placement to the world bounds, anchors to 0–1,
scale to 0.01–10, rotation to [0, 360) degrees and ordered zoom limits to
0–24. Edits retain the texture name. The tick checks the authenticated
author, stable account, current session, world reset and operation before
dispatch. The server policy caps a world at 128 public icons and one owner
at 32. Simultaneous changes by the same owner are excluded. Equal additions
by the same account and unchanged edits are idempotent. Persisted records
contain a stable account ID, generated symbol ID and the validated texture
fields. The database worker commits before publication. Icons are replayed
in ID order after the [initial resource](game-043-RequestData.md#map-visibility)
and world admission. Each viewer receives at most four records per tick.
The map queue keeps pending messages in order when the session is busy.
Public replay includes the author. A cancelled or failed request has no
success reply. The stock client removes a private copy optimistically when
sharing. A rejected addition can therefore disappear from the local map.

The [source-derived codec tests](../../../crates/protocol/tests/symbols.rs)
check the two metadata layouts and conditional zoom fields.
The [server tests](../../../crates/server/tests/unit/udp/replication/services/symbols.rs)
cover the SQLite transaction, ownership, vetoes, generation changes,
worker saturation, ordered replay and restoration.

**UNVERIFIED** — live packet bytes, bulk symbol download, text annotations,
restricted sharing, command 7, marker commands 1–2 and ordering in a real
multi-client session. Tests use independently constructed source-derived
records without adding capture coverage.
