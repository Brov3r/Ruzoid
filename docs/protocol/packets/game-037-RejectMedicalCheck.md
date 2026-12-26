# RejectMedicalCheck

[Packet index](README.md) · Game ID 37 · `86 00 25` · **Client → server**

## Reference layout

A client declines a [medical invitation](game-035-RequestMedicalCheck.md).
The reliable seven-byte message contains two big-endian fields after
the game marker and ID.

| Offset | Field | Meaning |
| ---: | --- | --- |
| 3 | i16 | Responding player's connection-local slot, zero for the primary player |
| 5 | i16 | Original requester's OnlineID, 0 through 1023 |

`PlayerRequestPacket.write/parse` uses ConnectionPlayer for the sender
and OnlinePlayer for the destination. In Build 42.23.0,
`RejectMedicalCheckPacket.processServer` calls `MedicalRequests.response`
with that destination as requester and the sender as responder.
`Requests.response` removes only the matching pair. No proximity test
is needed to decline. There is no reply, consent or health disclosure.

Ruzoid checks the admitted responder, shared medical request budget,
unexpired invitation and live requester generation. The tick dispatches
one immutable decline decision for that pair. A veto leaves the pending
invitation untouched. Success clears only that invitation. A duplicate,
wrong target, recycled ID or expired request cannot cancel another
invitation or grant access. A previous, independent consent is unchanged.

**UNVERIFIED** — Live client traffic for ID 37. The
[layout tests](../../../crates/protocol/tests/reference_entities.rs)
and [server checks](../../../crates/server/tests/unit/udp/replication/services/survivors.rs)
use source-derived examples. They add no fixture coverage for ID 37.
