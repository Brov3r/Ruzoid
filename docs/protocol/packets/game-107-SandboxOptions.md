# SandboxOptions

[Packet index](README.md#two-player-observations) · Game ID 107 · `86 00 6b` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 7097 | 1 | R | 22393 | 22393 |
| N | Server | 2 | 7097 | 1 | R | 22399 | 22405 |

Reference: `PacketTypes.PacketType.SandboxOptions`. Observed sizes are samples, not protocol limits.

## Interpretation

Exchange sandbox settings. The request carries serialized SandboxOptions. The server checks the sandbox capability before distributing settings to clients. A full options structure follows the envelope in both directions.

**UNVERIFIED** — Individual option encodings and live world changes.

## Source-derived layout

Authorized clients submit settings. The server loads, applies, saves and broadcasts them.
Clients load the received settings. The reference codec treats values as text and applies none.

Fields after the three-byte envelope are big-endian.

Four ASCII bytes SAND, i32 world version 253, i32 sandbox version 6, i32 option count, that many
UTF option name and UTF value pairs, then UTF preset name. The local count limit is 1024.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.SandboxOptions`, `SandboxOptions.save,
GameServer.receiveSandboxOptions, GameClient.receiveSandboxOptions`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.
