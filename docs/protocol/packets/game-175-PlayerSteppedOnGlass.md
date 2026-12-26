# PlayerSteppedOnGlass

[Packet index](README.md) | Game ID 175 | `86 00 af`

## Build 42.23.0 reference layout

The client sends the envelope above followed by a single big-endian
`ConnectionPlayer` i16. It selects a local player slot 0–3. The five bytes
contain no square, foot index, damage value or inventory reference.
`NetworkPlayerAI.checkBrokenGlass` checks the local player's previous
and current non-null squares. It reports a change onto a square with
loose broken glass. The source declares reliable delivery.

## Authority and effect

`PlayerSteppedOnGlassPacket.processServer` exempts invulnerable players,
seated vehicle occupants and players wearing shoes in positive condition.
It chooses either foot with equal probability. An existing deep wound with
glass on that foot needs no further treatment by this handler. Otherwise
it calls `BodyPart.generateDeepShardWound` and sends the private
[PlayerDamage](game-167-PlayerDamage.md#loose-glass-underfoot) update.
There is no separate acknowledgement, consumption of the glass, or
client-supplied target. Sources also include `ConnectionPlayer`,
`IsoGameCharacter.isSeatedInVehicle`, `isInvulnerable` and `BodyPartType`.

Ruzoid accepts only slot zero of the authenticated generation. Admitted
characters have no god mode or damaged shoe records. Seat transitions
clear the last on-foot contact. The tick explicitly excludes the sedan's
occupants when arming and consuming a step. Only
validated on-foot [movement](game-013-PlayerUpdateReliable.md) can establish
one contact. The destination must be a committed, unobstructed ground-level
[glass landing](game-137-AddBrokenGlass.md) in the current world reset.
Worn `base:shoes` at entry or report prevent injury. Socks alone do not.
Entering the world on glass, remaining on the same tile, a late shoe
removal or the absence of ID 175 cannot create a wound.

The tick processes accepted motion before actions. A report without a
matching entry never arms the next movement. Each entry can authorize
one draw, including when policy cancels it or the selected foot is
already injured. Existing injuries, dressings and concurrent inventory
or timed window actions are outside the supported contact path.
Leaving the tile cancels unsubmitted work. SQLite rechecks the landing
and original profile before committing the change. Only a successful
commit publishes damage. Cancelled or failed changes have no success reply.

**UNVERIFIED** on stock traffic for the [reference codec](../../../crates/protocol/src/reference/simulation.rs). Synthetic [layout tests](../../../crates/protocol/tests/reference_simulation.rs) cover structure only.

Cross-tick reordering of the movement and contact reports, actual foot
injury display and walking interruption on the stock client remain
**UNVERIFIED**.

## Multilevel windows

The contact decision uses the actor's current accepted tile including
its floor. The client cannot supply an alternative Z. Only the exact
[durable landing](game-137-AddBrokenGlass.md#multilevel-windows) may
cause the existing barefoot contact check. A pane or glass on the
same X and Y of another floor cannot grant that check. Live contact
above or below ground remains **UNVERIFIED**.
