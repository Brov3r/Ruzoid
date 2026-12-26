# VehicleTowingAttach

[Packet index](README.md) · Game ID 73 · `86 00 49` · **Server → client**

## Reference layout

The server announces a towing link when it adds a vehicle pair to its towing map.
The client records the first vehicle as towing the second. If both are already
loaded it creates a point constraint at the named attachments. This packet
requests no reply. [VehicleTowingDetach](game-074-VehicleTowingDetach.md) removes
the link.

After the game header come the following big-endian fields in order.

| Wire type | Meaning |
| --- | --- |
| i16 | Towing vehicle ID |
| i16 | Towed vehicle ID |
| UTF | Attachment on the towing vehicle |
| UTF | Attachment on the towed vehicle |

Each UTF has a signed nonnegative i16 byte length followed by UTF-8 bytes.
The reference reader checks both vehicle indices against the client map range
0–32,766. It never creates a constraint.

## Evidence

The Build 42.23.0 trip through frame 3500 contained four server messages of
25 bytes each, with `trailer` for both attachments. The
[sanitized frame 71](../../../crates/protocol/tests/fixtures/vehicles/link-attach.bin)
preserves these strings and maps the two vehicles to 1 and 2. A repeated pair
does not establish the order of distinct attachment names on the wire.

Sources include `PacketTypes.PacketType.VehicleTowingAttach`,
`VehicleManager.attachTowing`, `VehicleTowingAttachPacket.write/processClient`,
`VehicleID` and `VehicleIDMap`. Null vehicle variants and different attachment
names remain **UNVERIFIED** on the wire.

The sender in `VehicleManager.attachTowing` is the server. The client
cannot propose a link through this message. The current Ruzoid sedan
and wrecks have no active constraint. They receive only the initial
[towing map](game-075-VehicleTowingState.md#initial-registration).
