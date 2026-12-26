# VehicleRequest

[Packet index](README.md#two-player-observations) · Game ID 68 · `86 00 44` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 373 | 9 | 1 | R | 572 | 17062 |
| N | Client | 1256 | 9–13 | 2 | R | 1 | 47980 |

Reference: `PacketTypes.PacketType.VehicleRequest` and `VehicleRequestPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Request vehicle updates by ID. An i16 entry count precedes pairs of i16 vehicle ID and i16 requested update flags. The receiver chooses vehicle data to send. See [full state](game-069-VehicleFullUpdate.md) and [updates](game-070-VehicleUpdate.md).

## Observed request forms

The M and N requests contain one or two distinct nonnegative vehicle IDs. The
captured flags are 1 for a full update and 16384 for a relevance check.
`VehicleRequestPacket.processServer` treats the latter specially and may
send [VehicleRemove](game-076-VehicleRemove.md) if the vehicle is out of
range. `BaseVehicle.UpdateFlags` identifies the full-update bit.

| Flags in order | M count | N count | Example |
| --- | ---: | ---: | --- |
| 1 | 3 | 1 | N6009 |
| 16384 | 370 | 1252 | N1 |
| 1, 16384 | 0 | 1 | N46333 |
| 16384, 16384 | 0 | 2 | N46428 |

**UNVERIFIED** — other masks, the largest client list and whether each request
leads to a separate network response.

Ruzoid accepts the captured forms after the player has entered the world.
The tick checks up to eight envelopes per second per session. A relevance
probe for a known vehicle outside the viewer's inclusive square gets a
private [removal](game-076-VehicleRemove.md). Unknown IDs and in-range
probes have no reply. This follows `VehicleRequestPacket.processServer`,
`UdpConnection.isRelevantTo` and the grid range in `GameServer`. For one
active local player the horizontal radius is eight tiles times the
integer half of the grid width plus two chunks. Height does not enter
the comparison. Loading-area overrides are **UNVERIFIED**.

The full flag can refresh a saved [parked wreck](game-069-VehicleFullUpdate.md#parked-wrecks)
in range. It does not prevent checking an independent relevance flag
in the same list. Unknown and unsupported vehicles never get a partial save.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)

## Multiple visible vehicles

The 2026-12-26 Build 42.23.0 loopback observation after admission saw
a full request for vehicle 247 in frame 1276, followed by its
[full state](game-069-VehicleFullUpdate.md#client-binding) in frame 1280.
Frame 1300 contained three distinct probes in one reliable message,
IDs 247, 255 and 254 in that order. `VehicleManager.sendVehicleRequest`
accumulates flags keyed by ID. `VehicleRequestPacket.write` writes the
map size followed by entries, with no separate two-vehicle form.
The [complete 17-byte request](../../../crates/protocol/tests/fixtures/vehicles/three-probes.bin)
contains only the count, vehicle numbers and flags after the envelope.

The server validates the entire list before projecting anything. Ruzoid
limits a batch locally to 32 entries, rejects duplicate IDs, indices
outside 0–32,766, unknown flags and trailing data. The existing compact
`Request::Vehicles` view is limited to two entries. Larger batches use
`vehicles::requests`. The same session rate limit applies to all counts.
Each removal still requires a known vehicle outside that viewer's range.
This read-only visibility check has no gameplay decision.

Frame 3582 in the separate update stream carried ten distinct probes
in 45 bytes. The [fixture](../../../crates/protocol/tests/fixtures/vehicles/ten-probes.bin)
also verifies that the complete list is read before the first result.

## Active sedan requests

A nearby full request schedules a fresh [CarNormal](game-069-VehicleFullUpdate.md)
on the next tick. A client cannot request a spawn or install a script.
The server uses the latest accepted position even when the previous
checkpoint still shows the parking space. An out-of-view relevance
probe yields a private [removal](game-076-VehicleRemove.md).
