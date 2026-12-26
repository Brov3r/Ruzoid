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

## Stationary receivers on battery power

The two captured runs establish 356 reliable server updates for the
world-device form. `DeviceData.sendDeviceDataStatePacket` and
`receiveDeviceDataStatePacket` also define selector 0. It uses the same
address as selector 3, then the i16 selector **instead of** 3, followed by
one boolean byte for the on/off state. The resulting 23-byte envelope
switches the resolved receiver without touching its tuned frequency.
`GameClient.receiveRadioDeviceDataState` ignores unloaded squares and
unmatched devices. The sender iterates connected peers.

`DeviceData.update` consumes the stored `useDelta` per game minute on a
running battery device, with zero as a lower bound. It reports charge when
crossing a percent boundary, after ten minutes or on exhaustion. An empty
device also sends the off switch. Ruzoid derives these observations from
explicitly saved running receivers, using the active world clock. A new
session receives the current power and switch as independent reliable
records. A slow tick coalesces intermediate readings. Both fields are
reconstructed on restart from the saved calibration minute, charge and
drain rate. No map location or initial charge is inferred from a packet.

`PacketTypes.RadioDeviceDataState` also registers a client-to-server
processor. `GameServer.receiveRadioDeviceDataState` resolves a world
object before processing the requested state. Ruzoid does not admit
client charge or switch assignments. The timed toggle in
[122](game-122-NetTimedAction.md#curtain-pane-and-radio-requests) is
independent. **UNVERIFIED** — selector 0 on the wire, live reception across
chunk loads, inventory and vehicle devices, changing batteries and manual
toggles. No synthetic switch data receive capture credit.
