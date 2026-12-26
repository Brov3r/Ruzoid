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

The [solo run](../SOLO.md) showed an initial carry limit of eight on
re-entry and twelve when the same character received a complete body
update. Neither [169](game-169-PlayerHealth.md) nor [172](game-172-PlayerXp.md)
contains a carry limit. Ruzoid also sends the complete owner snapshot
on reliable ordered channel 10 after the local introduction receipt.
The saved body, bleeding state and Strength determine its value. This
one-time correction does not inflict an injury or award experience.
Every two seconds the [owner update](game-168-PlayerStats.md#current-owner-updates)
uses the latest committed body, including dressings, and recomputes
the carry limit when the survivor record changes.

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

### Shared survivor record

The body-part array starts at offset 13, after the envelope, online ID,
carry limit and corpse sickness. In N33, N12681 and N14602 its exclusive
end offsets are 1594, 1598 and 1614. The last two samples distinguish
an infected scratch on part 4 from a dressed scratch on the same part.
The wound infection flag is independent of the global infection statistic.
The same `BodyDamage.save` writer supplies this array inside the
[character](game-005-CreatePlayer.md#initial-body-and-player-state).
Ruzoid shares the bounded part reader and retains the original serialized
array through equipment changes. It never accepts a client damage snapshot.
Stock-client restoration of a dressed scratch is **UNVERIFIED**.

### Loose glass underfoot

The [glass report](game-175-PlayerSteppedOnGlass.md) calls
`BodyPart.generateDeepShardWound` on part 15 or 16. The normal, Fast Healer
and Slow Healer intervals match the deep wound row below. Both feet have
bleeding multiplier 0.2 in `BodyPartType`. `setDeepWounded`, `setHaveGlass`
and `generateBleeding` set the deep wound, glass and bleeding fields.
There is no direct ten-point health loss in this call. Ruzoid requires
an unwounded foot with 100 health, preserves that percentage, and sends
the committed record to the owner on ordered channel 10. Progressive
blood loss and interactions with existing foot injuries are **UNVERIFIED**.

### Bare-handed window strike

The local 42.23.0 run observed [ISSmashWindow](game-122-NetTimedAction.md)
at window frame 77. The client script's completion handler calls
`BodyDamage.setScratchedWindow` and requests a damage snapshot after a
strike with neither hand holding a weapon. Ruzoid allows empty slots
and held plain ComboItems, including the secondary-hand rag seen in the
[solo requests](game-122-NetTimedAction.md#building-window-request).
A newly broken pane and the owner's changed
save commit in one transaction. Only the owner receives the complete
ID 167 on ordered channel 10 after commit. A failed or cancelled action
does not publish damage. A retry does not roll another wound.

`BodyPart.SetScratchedWindow`, `generateDeepShardWound`, `generateBleeding`
and `BodyPartType` establish the two branches at default normal injury
severity. A hand or forearm (part 0 through 3) loses ten points of health.
The branch is an ordinary scratch with probability 6/7 or a deep wound
with glass with probability 1/7. These fields use the existing fixed-size
record, with neither a bandage nor a new wound infection.

| Branch | Normal timer | Fast healer | Slow healer | Bleeding before limb factor |
| --- | --- | --- | --- | --- |
| Scratched, bleeding, scratch timer | 12–20 | 5–10 | 20–30 | 30–60% of the scratch timer |
| Deep wound, glass, bleeding, deep wound timer | 15–20 | 11–15 | 20–32 | 70–100% of the deep timer plus 5–10 |

Timer values are game wound units. Samples include the lower bound and
exclude the upper bound. Multiply bleeding by 0.2 for hands and 0.3 for
forearms. Ruzoid selects among unwounded full-health limbs only and
refuses further strikes when none remain. It preserves all existing
wounds, the verified general body fields and thermoregulator. This
restriction avoids guessing at interactions with prior treatment.

The immediate carry limit uses the saved Strength and build traits before
the strike. `IsoGameCharacter.getWeightMod`, `IsoPlayer`,
`Moodle.update` and `BodyDamage.UpdateStrength` establish the base of
eight, truncation after scaling by skill, reductions for earlier bleeding
and injury and final truncation after the build modifier. The supported
save has no hunger, thirst, sickness or nearby corpse sources.
`PlayerDamagePacket.parse` replaces the addressed character's carry
limit, corpse sickness and body including thermal state.

The [solo check](../SOLO.md) showed Slight damage, Right Forearm,
Scratched and Bleeding on the stock client's Health tab.
The stock glass wound wire image and interactions with existing treatment
remain **UNVERIFIED**.
The server stores the immediate injury and dressing. It does not simulate
subsequent blood loss, healing or infection progression.

### Rag dressing

`BodyPart.setBandaged` clears the visible bleeding, scratch and deep wound
flags and closes the bandage XP gate. It preserves current health,
scratch or deep wound time, bleeding time and any glass. `ISApplyBandage.complete`
sets the remaining life to the item's power plus a uniform sample from
half to all of (Doctor level + 1), upper bound exclusive. A clean
`Base.RippedSheets` adds a four-byte life and 17 UTF-8 bytes to the
existing part. Its two-byte string length was already present. No
wound infection is introduced. This differs from N14602 in type and
infection, using the same two independent conditional fields.

The script calls [BodyPartSync](game-298-BodyPartSync.md) with mask
`0xc001966b8e`. Ruzoid uses the complete private ID 167 on ordered
channel 10 to deliver the committed [application](game-122-NetTimedAction.md#applying-a-rag-to-oneself),
including the cleared scratch flag absent from that mask. The private
[ID 298 delta](game-298-BodyPartSync.md#dressing-fields) uses reliable
unordered delivery in the same post-commit batch. The [solo check](../SOLO.md)
predates this extra delta and showed a white dressing and green
Bandaged status in place of the bleeding indicator. Exact partial-update
timing remains **UNVERIFIED**.

### Uncovering a window injury

The unmodified client requested removal in solo frame 12 of the removal
recording, using [ISApplyBandage](game-122-NetTimedAction.md) with no
item and a false application flag. `BodyPart.setBandaged(false)`
restores scratch, bleeding and deep wound flags when their respective
saved timers remain positive. It clears the type and life. Glass,
wound timers, health and the consumed bandage XP gate do not change.
Removing a clean rag thus restores the original 93-byte part width.
The [owner's item addition](game-125-AddInventoryItemToContainer.md)
and both IDs 167 and 298 are conditional on durable success. The partial
update sends the restored bleeding and deep wound flags and a zero-length
type. Only the complete correction restores the scratch flag.

The carry limit is recalculated from saved traits, skill and active
bleeding after removal and again on entry. Two or more bleeding parts
cost one point before trait scaling. Existing wounds retain a closed
[experience gate](game-172-PlayerXp.md#first-aid-experience) even after
the rag is removed. Worn-out dressings, other types and removal from a
different player remain **UNVERIFIED**.

[Codec and fixture tests](../../../crates/protocol/tests/vitals.rs)
