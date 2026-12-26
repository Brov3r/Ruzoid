# ChangeSafety

[Packet index](README.md#two-player-observations) · Game ID 23 · `86 00 17` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 2 | 15 | 1 | R | 10012 | 11728 |
| N | Server | 8 | 15 | 1 | R | 10013 | 47762 |

Reference: `PacketTypes.PacketType.ChangeSafety` and `SafetyPacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Change PvP safety. A short local player on input becomes an online ID on output. Two flags carry enabled and last, followed by f32 cooldown and toggle timers. N10012–10013 and N11728–11729 show the server independently updating flags and timers.

### Authoritative transition

The local 42.23.0 solo run against Ruzoid contains identical requests
in frames 76, 78, 85, 87, 88, 94, 95, 97 and 98. All nine match the
[sanitized request](../../../crates/protocol/tests/fixtures/cooperative/safety.bin).
The client reported enabled and last true with both timers at zero.
This is the state at the button press. `SafetyPacket.processServer`
requests a toggle on the resolved player. The owner's authoritative
state supplies the result. `SafetyPacket.processClient` replaces the
referenced player's safety once the client can resolve its online ID.

| Bytes | Field |
| --- | --- |
| 0–3 | Game marker and ID 23 |
| 3–5 | Big-endian i16 primary slot zero on input, assigned OnlineID on output |
| 5–7 | Enabled byte and previous-enabled byte, each zero or one |
| 7–11 | Big-endian f32 remaining combat cooldown in real seconds |
| 11–15 | Big-endian f32 remaining toggle time in real seconds |

`Safety.toggleSafety`, `SafetySystemManager.updateTimers` and
`ServerOptions` establish the default two-second timer. Turning protection
off clears enabled immediately and records last true. Turning it back on
records last false and leaves enabled false until the timer reaches zero.
The client ticks this same timer. The server sends a reliable unordered
update at the start of the transition. A later
[introduction](game-007-ConnectedPlayer.md) carries the current flags and
remaining time. Pending toggles prevent another state change.

Cooldown starts counting down only when the toggle timer is inactive.
`network.fields.hit.Player` adds the default three seconds on a processed
PvP hit from an unprotected player. An ordinary toggle adds no cooldown.
Ruzoid does not currently authorize such hits, so it never invents a
combat cooldown or accepts a client-provided one.

Ruzoid checks slot, current generation, reported initial flags and zero
timers before the tick dispatches a decision. Stale, excessive or
cancelled requests have no effect. The owner and confirmed observers
receive the resulting state. Updates wait for observer introduction and
coalesce to the current state if the connection lags. A bounded in-memory
history retains disabled protection for reconnecting accounts. Following
`SafetySystemManager.storeSafety` and `restoreSafety`, an in-progress
toggle is not resumed. A fresh safety object starts with last true.

**UNVERIFIED** on Ruzoid with two stock clients are active countdown
display, zone transitions, disconnect delay, PvP damage and combat lockouts.
No administrative override or protected-zone policy is implemented here.
