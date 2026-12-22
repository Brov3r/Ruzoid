# LoginQueueRequest

[Packet index](README.md) · Game ID 2 · `86 00 02` · **Both directions**

Ask for loading queue admission and allow the client to start loading.

Once [LoadPlayerProfile](game-004-LoadPlayerProfile.md) reaches the first missing slot, the client can enter
LoadingQueueState. In the new-character run the player first pressed Play
in the editor. The returning player proceeded directly to loading.
Both directions use reliable ordered delivery on channel zero.

The client sends exactly `86 00 02`. Both server replies are `86 00 02 01`.
The final byte denotes ConnectionImmediate. A318 uses index 3 and B248
uses index 4. The official server can wait for capacity, but neither trace
includes PlaceInQueue. **UNVERIFIED** — wait-list
payloads, capacity policy and position updates.

A320 and B250 are `86 00 2b 01 01` in reliable unordered records. They
request ZombieOutfitDescriptors, confirming progress beyond the queue.
Next come PlayerZombieDescriptors, RadioData and WorldMap requests in
both captures, followed by Checksum at A351/B285. Those later world-loading
steps are separate from profile enumeration and admission.

The server replies under the same ID. The client handles byte `01` by
entering GameLoadingState and requesting [resource 1](game-043-RequestData.md).
Ruzoid admits immediately because a player slot is already reserved.
See `QueuePacket`, `LoginQueue`, `LoadingQueueState` and the
[profile timeline](game-004-LoadPlayerProfile.md#two-observed-paths).

## Live verification on 2026-12-21

The stock Build 42.23.0 client used the isolated no-Steam profile on IPv4
loopback. Local times are from the respective Ruzoid and client logs.

| Milestone | Empty roster | Returning sample B |
| --- | --- | --- |
| Ruzoid sent the living slot-zero profile | — | 23:07:18.952 |
| First empty slot | 0 at 23:09:29.789 | 1 at 23:07:18.962 |
| Client exited MainScreenState | 23:10:11.775 | 23:07:19.028 |
| Client requested queue admission | 23:10:12.062 | 23:07:19.287 |
| Ruzoid sent ConnectionImmediate | 23:10:12.063 | 23:07:19.289 |
| Client exited LoadingQueueState | 23:10:12.067 | 23:07:19.304 |
| Ruzoid received ZombieOutfitDescriptors request | 23:10:12.590 | 23:07:19.962 |
| Client logged connection loss after process exit | 23:10:22.596 | 23:07:29.968 |

With an empty roster, the client displayed the four spawn regions, followed
by the profession and traits screen and then the appearance editor. Selecting
Muldraugh and continuing with defaults reached Play. The client sent the queue
request only after Play. The returning run proceeded directly to loading.

Both historical checks ended successfully at the first loading resource request. They
did not send that resource or reach the later CreatePlayer exchange.
The later persistence experiment in [LoadPlayerProfile](game-004-LoadPlayerProfile.md) extended these checks.

[Fixture tests](../../../crates/protocol/tests/profile.rs) · [Reference joins](README.md#evidence-and-units)
