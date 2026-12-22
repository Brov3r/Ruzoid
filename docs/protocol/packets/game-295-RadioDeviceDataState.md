# RadioDeviceDataState

[Packet index](README.md#two-player-observations) · Game ID 295 · `86 01 27` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 160 | 26 | 1 | R | 2402 | 16858 |
| N | Server | 196 | 26 | 1 | R | 9 | 45940 |

Reference: `PacketTypes.PacketType.RadioDeviceDataState`. Observed sizes are samples, not protocol limits.

## Power of a world device

All M and N examples select world device type 1, including N9–10.
After the one-byte type come four i32 fields for X, Y, Z and object
index in the square. State selector 3 is an i16. A single f32 power
fraction completes the 26-byte envelope.

`GameClient.receiveRadioDeviceDataState` resolves the loaded square and
indexed device before `DeviceData.receiveDeviceDataStatePacket` applies
the power update. Sending meaningful updates requires authoritative
world objects.

**UNVERIFIED** — vehicle, inventory, other state selectors and client updates.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
