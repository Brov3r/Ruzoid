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

## Single-edge climb entries

Two client-to-server enters carry the geometry of a proposed crossing.
The [sanitized M9890 window](../../../crates/protocol/tests/fixtures/services/87-m9890.bin)
goes east from (100,100,0) to (101,100,0) through object 2. The
[M10063 fence](../../../crates/protocol/tests/fixtures/services/87-m10063.bin)
goes south from (102,106,0) to (102,107,0). The common envelope position
was sanitized independently, so it cannot establish the true starting
square of M10063. A live receiver must authenticate the player, check both
the reported position and the actual starting square, then verify the
specific obstacle and landing against the current world.

Both use stage 0, outer state, exactly one named event with an empty UTF
value, UTF `outcome=success` and false `zombie_on_floor`. `prev_state`
uses tag 33 and a qualified UTF class name. Table keys may arrive in any
order. The common integer fields are big-endian.

* `ClimbThroughWindowState` has `EventClimbWindow`, false `scratched`
  and previous `zombie.ai.states.IdleState`. Its `params` (tag 34)
  carries start X/Y and end X/Y in whole tiles (four i32), signed i8
  floor, opposite X/Y (two i32), u8 direction and the climbing player's
  i16 online ID and u8 character type 1, which must match the envelope.
  A present NetObject has u8 marker 1, i16 zero-based ordinal, host X/Y
  (two i32) and signed i8 floor. The final u8 flags assign 1 to a permitted
  climb, 2 to scratching, 4 to a counter, 8 to a floor and 16 to a rope.
  Only flags 9, opposite equal to end, and an object on the north or west
  edge owner at the larger coordinate on the crossed axis qualify.
* `ClimbOverFenceState` has `EventClimbFence` and previous
  `zombie.ai.states.player.PlayerMovementState`. The i32 fields
  `start_x`, `start_y`, `end_x`, `end_y` and `z` use tag 0. The i32
  `dir` uses tag 32. In M10063 only the boolean fields `run` and
  `solid_floor` are true. `sheet_rope`, `scratch`, `collidable`, `sprint`
  and `counter` are false.

`IsoDirections` and both states' positioning methods confirm cardinal
ordinals 0 north, 2 west, 4 south and 6 east. Their `isIgnoreCollide`
methods restrict displacement to the declared endpoints' rectangle on
the same floor. Ruzoid exposes only a one-tile cardinal segment, map
coordinates 0–65535, levels −32 through 31 and object ordinals 0–127.
The limits are local policy. Unsupported combinations still pass through
the existing structural decoder when well formed. Neither climb qualifies
as a standalone visual relay. No health effect follows from the accessor.

### Ruzoid movement

A matching [one-edge crossing](../../COLLISION.md#a-single-controlled-crossing)
can grant a short permission to the current session. It cannot change
coordinates. Only a later authorized player report moves the actor.
A duplicate cannot renew the permission. Blocked movement uses the
[private correction](game-223-Teleport.md#blocked-step).

### Lifetime and receiver

`StateManager.enterState` queues the transition in `NetworkState`. Both
climb constructors enable enter and square synchronization and disable
exit synchronization. `StateManager.exitState` therefore supplies no
matching stage 2 for either climb. `StatePacket.write` carries no start
timestamp or duration. On an observing client `processEnterState` queues
the event until `StatePacket.isAway` clears, using the same floor and
`State.awayCheckDistance` of 0.2 tiles in Manhattan distance. This observer
test does not authorize movement. The entry outcome can change during
animation. **UNVERIFIED** exact duration, successful completion, other
run or previous-state combinations, and server relay of these two forms.

Sources for the nested fields are `ClimbThroughWindowPositioningParams`,
`PZNetKahluaTableImpl`, `CharacterID`, `NetObject`,
`ClimbThroughWindowState` and `ClimbOverFenceState` in Build 42.23.0.
The calls in `IsoGameCharacter.climbThroughWindow` and
`climbThroughWindowFrame` can emit the same window event. The event alone
cannot identify glass. `climbOverFence` checks both
`IsoWindow.canClimbThroughHelper` and `IsoGridSquare.isPlayerAbleToHopWallTo`.
The latter excludes a crossing over a same-axis pane even if a hoppable
sprite shares the square. A request involving a damaged window can have
a randomized scratch, as shown by
`ClimbThroughWindowState.getClimbThroughWindowPositioningParams`. The
reported absence of an injury does not prove a landing is safe.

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
