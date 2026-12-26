# HiddenAuthors

[Packet index](README.md) · Game ID 38 · `86 00 26` · **Both directions**

## Both directions

HiddenAuthors uses reliable ordered delivery on channel 0. A one-byte boolean
sets the listed authors to hidden (1) or visible (0). A signed byte counts
0–127 names, each a big-endian signed 16-bit byte length followed by UTF-8.
Names are exact account spellings. There is no viewer field.

The map UI updates its local hidden set and sends one name. The receiver
checks the submitted names against connected usernames and changes only
the authenticated viewer's set. The normal edit produces no reply. On entry
the server sends this viewer's existing hidden names with flag 1 in batches
of up to 127, including authors who have since disconnected. Receiving either
flag changes the client's local set without sending an edit back. World map
symbols use the set when filtering by author. This does not grant access
to symbols or change [faction position markers](game-118-WorldMapPlayerPosition.md).

Evidence from Build 42.23.0 includes `PacketTypes.PacketType.HiddenAuthors`,
`HiddenAuthorsPacket` (settings, consistency and both processors),
`HiddenAuthors.setAuthorHidden`, `HiddenAuthors.clientSetAuthorHidden`,
`GameServer.receivePlayerConnect` and `WorldMapBaseSymbol`'s author filter.

## Ruzoid

The tick accepts one active author's exact login per edit after the viewer's
initial load. It keeps at most 254 hidden accounts per viewer and world reset,
one pending operation per viewer and no duplicate decisions for unchanged
membership. The account worker restores the viewer's own set and persists
approved changes in SQLite. An edit whose actor or author departs before
submission cannot affect a replacement. A submitted write completes once,
even if the submitting generation leaves. Policy vetoes and failed writes
restore the prior flag privately when the viewer still matches.

**UNVERIFIED** on the wire in either direction. The
[structural tests](../../../crates/protocol/tests/reference_entities.rs)
use synthetic examples. The storage limit and corrective use of the client
processor are Ruzoid policies. Uploading or distributing shared symbols
is outside this packet.
