# PlayerDamage

[Packet index](README.md#two-player-observations) · Game ID 167 · `86 00 a7` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 368 | 2353–2369 | 5 | RO-10 | 461 | 17060 |
| N | Server | 678 | 2353–2373 | 3 | RO-10 | 33 | 47959 |

Reference: `PacketTypes.PacketType.PlayerDamage` and `PlayerDamagePacket`. Observed sizes are samples, not protocol limits.

## Full body snapshot

The server transmits an i16 OnlineID, i32 maximum carry weight and f32
corpse sickness rate. The remaining bytes follow the version-253 body
damage layout also used in [character creation](game-005-CreatePlayer.md#offsets-in-a672).
All numbers use big endian. Flags occupy one byte each.

| Complete frame | Bytes | Extra fields relative to the 2353-byte form |
| --- | ---: | --- |
| N33 | 2353 | None |
| N12681 | 2357 | One wound infection level |
| M4898 | 2361 | Two wound infection levels |
| M5298 | 2365 | Three wound infection levels |
| M6572 | 2369 | Four wound infection levels |
| N14602 | 2373 | One wound infection level, one bandage life and a 12-byte bandage label |

The 17 parts use [health order](game-169-PlayerHealth.md#body-part-order).
Each part occupies 93 bytes before conditional fields and text content.

| Order | Fields in each part |
| --- | --- |
| 1 | Cut, bitten, scratched, bandaged, bleeding, deep wound, fake infection, infection flags |
| 2 | f32 health and, when bandaged, f32 bandage life |
| 3 | Wound infection flag and optional f32 infection level |
| 4 | Seven f32 values for cut, bite, scratch and bleeding times, alcohol, added pain and deep wound time |
| 5 | Glass, bandage XP and stitched flags, f32 stitch time, stitch XP and splint XP flags, f32 fracture time |
| 6 | Splint flag false, bullet flag, f32 burn time, burn wash flag, f32 last burn wash time |
| 7 | Empty splint item and bandage type, each prefixed by i16 UTF-8 byte length |
| 8 | Six f32 values for cut time again, wetness, stiffness, comfrey, garlic and plantain |

After the 17 parts come the [38 main body bytes](game-168-PlayerStats.md#main-body-fields)
and a true thermoregulator flag. The 720-byte thermal record starts
with nine f32 values for set point, metabolic rate, actual rate, target,
body and core heat deltas, thermal damage, damage counter and duration.
An i32 count of 17 precedes the nodes. Each has an i32 part index in
ascending order and nine f32 values for internal and skin temperature,
heat delta, primary and secondary deltas, insulation, wind resistance,
body wetness and clothing wetness.

`BodyDamage.save` and `Thermoregulator.save` establish the conditional
boundaries. Splints, absent thermoregulation and other optional-field
combinations remain **UNVERIFIED**. The codec transmits measurements
without simulating injuries or treatment.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
