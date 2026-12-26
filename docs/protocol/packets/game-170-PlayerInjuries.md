# PlayerInjuries

[Packet index](README.md#two-player-observations) · Game ID 170 · `86 00 aa` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 370 | 25 | 1 | RO-9 | 459 | 17058 |
| N | Server | 683 | 25 | 1 | RO-9 | 31 | 47956 |

Reference: `PacketTypes.PacketType.PlayerInjuries` and `PlayerInjuriesPacket`. Observed sizes are samples, not protocol limits.

## Movement modifiers

The 25-byte records in N31 and M459 consist of the three-byte envelope,
an i16 OnlineID and five big-endian f32 values for IdleSpeed, StrafeSpeed,
WalkInjury, walk speed and run speed. They carry movement modifiers.
[PlayerHealth](game-169-PlayerHealth.md) carries the individual part
percentages. WalkInjury is zero throughout both recordings. Its impact on
simulation remains **UNVERIFIED**.

In addition to [owner synchronization](game-168-PlayerStats.md#reference-synchronization-cadence),
the reference server sends this packet to an arriving observer for an
existing live player. M3756 introduces the remote survivor, M3758 carries
[State](game-087-State.md) and M3759 carries the movement modifiers on
ordered channel 9. `PlayerDataRequestPacket.processServer` also sends
these fields after an authorized appearance refresh. Ordering across
these channels can differ on delivery.

## Supported owner projection

`IsoPlayer.updateMovementRates` and `calculateWalkSpeed` supply
`NetworkPlayerAI` with the animation variables computed by
`IsoGameCharacter.calculateWalkSpeed`. The receiving player's multiplayer
branch uses the network walk and run rates. `PlayerInjuriesPacket.parse`
also sets IdleSpeed, StrafeSpeed and WalkInjury. These values do not
authorize a position change and require no reply.

Ruzoid sends this [owner update](game-168-PlayerStats.md#current-owner-updates)
on ordered channel 9 every two seconds at rest or while walking in the
verified interiors below. It excludes bags, cartons and loads whose
unequipped weight cannot establish a ratio below one. Equipped items have
a 0.3 factor in `defines.lua` and `InventoryItem.getEquippedWeight`, so
the sum of full item weights is conservative. `Moodle.update` and
`MoodleStat` give no Heavy Load or Endurance penalty in this subset.
The profile requires normal temperature, resting thermal records and no
additional injuries to the torso, head, neck, groin or legs. There are no
active movement slows. The first aim or strafe state ends eligibility
for this session because `PlayerStrafeState` can set a retained speed.

* IdleSpeed is 0.01 at full endurance. The unset StrafeSpeed fallback is
  1.0. Both are visible in N31.
* `BodyPart` sets both foot deep-wound divisors to 15. For a
  [glass shard](game-175-PlayerSteppedOnGlass.md), an exposed foot adds
  one plus the deep wound timer divided by 15. A dressed foot adds
  half the sum of 0.7 and the same timer quotient.
  `getFootInjurySpeedModifier` alternates from Groin (index 10), making
  the sum negative when the right foot contributes more than the left.
* `calculateBaseSpeed` starts at 0.8. For Adrenaline Junkie, panic above
  65 adds 0.2 and panic above 80 adds 0.25 instead. The full speed
  multiplier is one with intact shoes or 0.85 barefoot. The base is
  reduced by half the fractional loss. Walking applies the multiplier
  once more if the absolute injury value is at most 0.1.
* The run rate uses that adjusted base before the extra walk factor.
  Subtract 0.15, multiply by the full speed multiplier, add Sprinting
  level divided by 20 and subtract the absolute injury value divided
  by 1.5. Both speeds have a ceiling of one. No lower clamp appears
  in this calculation. N31 has walk 0.8 and run 0.65.

### Verified floors

The Build 42.23.0 client map (Steam build 27379912) was checked offline.
`Muldraugh, KY` cell headers 42_40, 44_26, 31_44 and 22_20 provide room
rectangles. The corresponding `world_*.lotpack` stacks have interior
carpet or tile and wood floors throughout these inclusive ground-level
ranges, with no sand, natural floor or tree. The check used local header
indices and the eight-by-eight placement order described in
`tools/discover_map.rs`. Five indoor plant positions are conservatively
excluded. The bounds only select terrain modifiers.

| Spawn region | X | Y | Excluded (X, Y) |
| --- | --- | --- | --- |
| Muldraugh | 10766–10773 | 10267–10276 | None |
| West Point | 11304–11311 | 6668–6674 | (11307, 6668) |
| West Point | 11305–11308 | 6675–6676 | None |
| Rosewood | 7975–7982 | 11398–11406 | (7975, 11398), (7982, 11398), (7975, 11406), (7979, 11400) |
| Riverside | 5738–5744 | 5257–5265 | None |
| Riverside | 5742–5743 | 5256 | None |

Other surfaces, observed response to signed foot injuries, run-state
updates and observer delivery on Ruzoid remain **UNVERIFIED**.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)

### Map-derived indoor floor selection

The original four regions above are regression samples. The offline
scanner joins room membership to a solid floor with a supported
interior carpet or tile-and-wood family. It excludes indoor vegetation,
natural terrain, sand and trees. Adjacent columns are encoded as runs
on the same signed floor and row. A positive lookup authorizes only
the existing terrain modifier branch. It grants no move or access to
items and cannot override either a timed action or the server's speed
checks. See also [bleeding](game-094-AddBlood.md#bleeding-on-verified-floors).
