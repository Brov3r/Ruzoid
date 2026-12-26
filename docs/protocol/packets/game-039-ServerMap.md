# ServerMap

[Packet index](README.md#two-player-observations) · Game ID 39 · `86 00 27` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 24 | 26 | 1 | RO-4 | 448 | 10687 |
| N | Server | 7 | 26 | 1 | RO-4 | 4124 | 5834 |

Reference: `PacketTypes.PacketType.ServerMap` and `ServerMapPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Report server map loading. N4124 starts with local slot 0, i32 center X and Y and byte width 13. Nine loading flags precede a zero i32 corrupt-chunk count. These flags describe loaded server cells.

`ServerMapPacket` writes flags by row with X varying first. Ruzoid keeps
this nine-flag list in wire order. N4124 has no loaded cells, M507 has
two and N4261 has six. All 31 M/N records use the primary slot and width
13. Ruzoid validates each flag and the exact 26-byte length.

`ClientServerMap` groups eight chunks per side into a 64-tile cell.
For a width of 13 chunks, start six chunks before the center chunk
on each axis and find the containing cell. The three-by-three array
starts there. A client with no matching loaded cell treats the requested
chunk as unavailable. A corrupt chunk also counts as unavailable.
The reference sends updates when the covered cell range or load state
changes. A nonzero corrupt list would follow the count as i32 values,
each packing the chunk X and Y coordinates in the upper and lower halves.

## Readiness boundary

`ServerMapPacket.parse` installs the grid in the client's local slot
and replaces the loaded flags and corrupt list. `ClientServerMap.isChunkLoaded`
uses the corresponding cell flag. `BaseVehicle.isNullChunk` treats an
unavailable valid chunk as missing, and `ClientServerMap.render` can shade
unavailable chunks and draw barriers along loaded edges.

The [development scanner](../../../tools/map-discovery.md#complete-base-map-cells)
marks a 256×256-tile source cell only after validating all 1,024 chunks
and exhausting its lot pack. One bit covers sixteen complete 64×64-tile
server cells. The 4,065 validated source cells cover 65,040 server cells.
An empty chunk counts toward completeness. An address match in a sparse
object index cannot establish coverage.

Ruzoid enables reports after the embedded indices and persisted world
changes are ready. A true flag means the server can serve the checked
unchanged base via [41](game-041-RequestZipList.md) and
[42](game-042-NotRequiredInZip.md), with separate object changes. It makes no claim of native collision simulation or
changed chunk serialization. Outside coverage each flag is false.
The empty corruption list applies only to this fully scanned subset.

## Live grid updates

The 16:09:10 stock-client admission to Ruzoid reported a negotiated
width of 15 chunks. This is a session observation, independent of the
width-13 M/N captures. `ClientServerMap` computes the number of flags
per axis as 1 + ceil((width − 1) / 8). Both widths therefore use the
same 26-byte envelope with nine flags. `ServerMapPacket.write` places
the original chunk width at offset 12. `parse` uses that value when
constructing the local player's grid.

`ClientServerMap.getMinX/getMinY` subtract half the negotiated width
in whole chunks from the center chunk before division by eight.
The offset is six chunks for 13 and seven for 15. For example, eastbound
motion crosses a boundary at tile 10800 for width 13 and 10808 for 15.

The tick reads the primary character's accepted position on foot or in
a vehicle. It sends a reliable ordered message on channel 4 at first
admission and when the minimum server cell changes on either axis.
The previous minimum belongs to one session generation. Range changes
are significant even if all nine flags stay equal. Full queues defer
the latest state and do not advance the last delivered minimum. No
gameplay decision or client reply is involved.

**UNVERIFIED** — a captured width-15 response, widths other than 13 and 15,
nonzero corrupt lists and live driving with this autonomous coverage source.
