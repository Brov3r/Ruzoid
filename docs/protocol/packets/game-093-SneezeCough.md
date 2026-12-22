# SneezeCough

[Packet index](README.md#game-packets) · Game ID 93 · `86 00 5d` · **Server to client**

## Source-derived layout

The server announces a cough or sneeze. The client plays a voice cue, displays text and can
animate a local player.

Fields after the three-byte envelope are big-endian.

i16 player OnlineID and u8 flags. Bit 0 selects cough when set and sneeze otherwise. Bit 1
muffles the cue and bit 2 selects the second sneeze variant.

Build 42.23.0 sources include `PacketTypes.PacketType.SneezeCough`, `SneezeCoughPacket`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
