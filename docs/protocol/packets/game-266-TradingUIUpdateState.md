# TradingUIUpdateState

[Packet index](README.md#two-player-observations) · Game ID 266 · `86 01 0a` · **Both directions**

## Build 42.23.0 evidence

The three-byte header contains the marker and a big-endian game ID.
The size below includes this header and excludes RakNet framing.
S denotes the two-player Ruzoid services run.

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| S | Client | 1 | 8 | 1 | RO-0 | 2118 | 2118 |

## Window closure

`TradingUIUpdateStatePacket` uses the two big-endian i16 references from
[RequestTrading](game-261-RequestTrading.md) followed by a one-byte
`TradingState` ordinal. S2118 repeats the sender slot and destination
of S2002. The final byte is zero, corresponding to `WindowWasClosed`.
Delivery is reliable ordered on channel 0.

The reference handler clears a matching pending request on window closure.
Relaying the state also depends on the active trading pair and its current
state. The recorded client request alone cannot establish that a trade
was active or that either inventory changed.

**UNVERIFIED** — other state ordinals on the wire, server notifications
and completed exchanges.

[Sanitized fixture tests](../../../crates/protocol/tests/trading.rs)

## Agreement and closure

`TradingState`, `TradingUIUpdateStatePacket`, `TradingManager.update` and
`ISTradingUI.finalizeDeal` establish the following meanings. Server relays use
the actor's online ID instead of the local slot and retain the destination
online ID. The one-byte state follows both IDs in either direction.

| Value | Meaning | Effect |
| --- | --- | --- |
| 0 | Window closed | Withdraw a pending request, or close an active exchange and notify the peer. |
| 1 | Sealed | Agree to both current offers. |
| 2 | Unsealed | Retract the actor's agreement. |
| 3 | Finalized | With both seals present, request one atomic settlement and notify the other participant after commit. |

Ruzoid invalidates both seals on any offer edit. It checks both generations,
proximity, ownership, unchanged item records and capacity again before submission.
Empty deals cannot settle. Departure before submission aborts the exchange.
After submission the single writer determines the outcome, even on disconnect.
A successful exchange writes its audit record with both inventories and issues
[removals](game-126-RemoveInventoryItemFromContainer.md) before
[additions](game-125-AddInventoryItemToContainer.md) on inventory channel 1.
Cancellation or a failed write cannot transfer items. A failed write closes
the windows. A policy refusal at finalization uses the same private
closure notices. Retries cannot resubmit a consumed agreement.

The tick rechecks an open exchange on movement and committed inventory
changes. Leaving the shared floor or two-tile radius, losing visibility,
equipping or losing an offered instance, or changing its saved record
causes one state-zero notice to each participant. No new request is needed.
This server cleanup policy is **UNVERIFIED** on a stock pair of clients.
