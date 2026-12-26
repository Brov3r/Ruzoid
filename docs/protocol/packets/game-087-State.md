# State

Ruzoid also observes accepted `PlayerAimState` and `PlayerStrafeState`
reports when selecting [owner movement updates](game-170-PlayerInjuries.md#supported-owner-projection).
The occurrence rules out the initial StrafeSpeed fallback for this
session. Client-supplied animation values never set authoritative rates.

[Packet index](README.md#two-player-observations) · Game ID 87 · `86 00 57` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| L | Client | 71 | 59–165 | 11 | RO-0 | 220 | 2911 |
| M | Client | 189 | 59–352 | 19 | RO-0 | 476 | 15569 |
| M | Server | 2 | 59 | 1 | RO-0 | 3758 | 7477 |
| N | Client | 336 | 59–234 | 37 | RO-0 | 447 | 47735 |
| N | Server | 311 | 59–234 | 37 | RO-0 | 4122 | 47745 |
| R | Client | 23 | 59–228 | 9 | RO-0 | 55 | 883 |

Reference: `PacketTypes.PacketType.State` and `StatePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Synchronize player state transitions. Three f32 coordinates, short online player ID and character type byte 1 precede a qualified UTF state name, substate flag, i32 count of tagged key/value pairs, i32 count of UTF variable pairs and i32 stage (0 enter, 1 execute, 2 exit). Examples include N477 idle, N6183 movement and N15965 sitting. Keys use tag 1. Values include booleans (5), floats (28), longs (29), directions (32), stage (37) and variable maps (38). The ordering of table keys differs between clients. N has 21 client fitness executions without a server relay. Never dispatch code from a supplied class or apply XP based on an animation.

**UNVERIFIED** — Unseen state classes, extensions and game effects of actions.

## Ruzoid processing

All 932 state observations across M, N, L and R were decoded and encoded
again with their original coordinates, identity and field order. Every
envelope matched. This counts observations, including the overlap of M
and N. It is not a unique-event count.

A state is eligible for visual delivery only for idle, movement, strafe,
aim, sitting on the ground, rising, the recorded extra animations and
fitness entry or exit. The server requires the authenticated online ID
and rebuilds the coordinates from the last position accepted by the tick.
It checks the receiver's current visibility and generation. Actions that
refer to world objects, attacks, bumps, climbing and changes to equipment
are parsed but do not bypass their respective simulation requirements.

[Sanitized fixture tests](../../../crates/protocol/tests/services.rs)

## Live action samples

Run S is the two-client Ruzoid session with stock Build 42.23.0.
S1894 supplies the UTF value `ChewNails` for `ext` and an empty-valued
`EventDoExt`. S2803–2804 and S2817 use `PlayerEmoteState` with true
`playing` (tag 5), UTF `emote` (tag 1) set to `shout`, an empty
`EventEmote` and enter stage. The substate exits with the name still
set at S2829. S2830 clears the name and exits the outer state. The key
types agree with `PlayerExtState` and `PlayerEmoteState`. Other emote
names other than the wave below remain **UNVERIFIED**.

The stock client sent `wavehi` in V2040 (outer enter), V2041 (nested
enter) and V2050 (nested exit), followed by an empty name in V2051.
Only that literal is added to the existing gesture policy. The name
does not grant movement, action or inventory authority.
