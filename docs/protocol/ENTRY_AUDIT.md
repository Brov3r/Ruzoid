# Entry and first movement audit

Scope covers the unmodified [Build 42.23.0](VERSION.md) client with Steam disabled.
Across [M, N, L, R and S](packets/README.md#two-player-observations), 8,094 complete
game envelopes covered 16 of the 17 IDs below. The separate [denial tests](packets/game-102-AccessDenied.md)
cover ID 102. Observed delivery agreed with the packet settings. IDs 1–7 use reliable ordered
channel 0, ID 13 uses reliable ordered channel 5 and the rest use reliable unordered delivery.
Loading handlers and direct dispatch matter when interpreting the direction flags.

## Confirmed gaps and priorities

| IDs | Evidence and action |
| --- | --- |
| [13](packets/game-013-PlayerUpdateReliable.md) | N34811 → 34813 and N34830 → 34832 are 50-byte path reports with a single idle variable. The original 55-byte-only path check dropped both. Cover both lengths and validate the waypoint independently of the current position. |
| 7, 13, [15](packets/game-015-PlayerDataRequest.md) | N5836 → 5844 and N5933 → 5934, 5937 include appearance, equipment, role and injuries. `PlayerDataRequestPacket.processServer` checks visibility and range and also requests state sync. Ruzoid refreshes appearance and role. Add the authoritative equipment, state and injury refresh as those systems become available. |
| 13, [105](packets/game-105-PlayerTimeout.md) | `GameServer` can refresh a silent living player on foot after two seconds. `GameClient.timeoutRemotePlayers` removes a remote after five seconds. Ruzoid publishes accepted reports on change notifications, with no silent-player timer. Test a stalled sender and send a stationary update before expiry. Keep range loss separate from departure. |
| 4, 5, 7, 105 | M3151–3178 and M7444–7478 show slot-zero replacement after death. Creation precedes the two-step [ConnectCoop](packets/game-008-ConnectCoop.md) exchange. The old identity times out before a fresh introduction on the same connection. Ruzoid currently admits a living primary save or initial creation only. Implement replacement with the death lifecycle. |
| [41](packets/game-041-RequestZipList.md), [42](packets/game-042-NotRequiredInZip.md), 194 | All 2,443 chunk entries had zero CRC. Ruzoid returned `SameOnServer` for all 1,013 L/R/S entries. This only tests fresh base terrain. Before supporting edits, distinguish missing, stale and matching cache entries, send changed chunks and serve indoor region changes. |

## Boundaries for future captures

* **1, 102.** Ruzoid permits password method 1. Four stock refusal samples
  verify the framing. Other authentication methods and precedence of simultaneous
  refusals remain **UNVERIFIED**.
* **2–4.** Immediate queue admission and the zero i64 completion reply match A/B.
  `QueuePacket` also carries a queue position and server statistics. `LoadPlayerProfilePacket`
  can scan four slots. Queued admission, dead saves and populated secondary slots
  remain **UNVERIFIED**. The first absent slot ends the scan.
* **6, 7, 13.** The signed grid width is clamped to 12–20. Ordinary stock movement
  tests the predicted sender position against the observer's square. Ruzoid uses
  accepted positions for both. Privileged visibility remains **UNVERIFIED**.
* **42.** `WorldStreamer` sends cancellations through `NotRequiredInZipPacket` as
  an i32 count and i32 request numbers. `PlayerDownloadServer` writes the reverse
  direction directly with an extra result byte per number. No cancellations appeared
  here. Keep this direction **UNVERIFIED** until captured.
* **43, 117.** Region numbers are one-based. The four regions in A/B describe those
  worlds. After multipart connection details, `RequestDataPacket.sendNextRequest`
  retains operation 3 and resource 0 and writes just those selectors from the client.
  Accept this five-byte signal without advancing credit. Operation 4 at the 204,800-byte
  transfer window remains **UNVERIFIED** on the wire.
* **100.** `TimeSyncPacket.setData` refreshes only the sender's clock. Keep
  accepting a previous server sample on resampling. A nonzero initial reading
  remains **UNVERIFIED**.
