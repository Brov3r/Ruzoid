# VehicleTowingDetach

[Packet index](README.md) · Game ID 74 · `86 00 4a` · **Server → client**

## Reference layout

When the server detaches a towing pair it sends two big-endian i16 fields
after the header, first the towing vehicle ID and then the towed vehicle ID.
There are no attachment names. The client removes towing-map entries for both
IDs and breaks the constraint on each loaded vehicle independently. This
packet requests no reply. See [VehicleTowingAttach](game-073-VehicleTowingAttach.md)
for the corresponding link.

The reference reader accepts the observed two-vehicle form and checks that
each index is in the client map range 0–32,766. It makes no state changes.

## Evidence

The Build 42.23.0 trip through frame 3500 contained three seven-byte server
messages with the same ordered pair as ID 73. The
[sanitized frame 2898](../../../crates/protocol/tests/fixtures/vehicles/link-detach.bin)
uses vehicle IDs 1 and 2 in that order.

Sources include `PacketTypes.PacketType.VehicleTowingDetach`,
`VehicleManager.detachTowing`, `VehicleTowingDetachPacket.set/write/processClient`,
`VehicleID` and `VehicleIDMap`. A missing vehicle can produce −1 in the setter.
This variant remains **UNVERIFIED** on the wire and outside the reference reader.

This server notification breaks a real constraint. A client copy is not
a request and sending a detach for an absent link is not a supported
refusal. Ruzoid has no links to remove from the initial
[towing map](game-075-VehicleTowingState.md#initial-registration).
