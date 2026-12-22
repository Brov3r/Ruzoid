# PlayerDataRequest

[Packet index](README.md) · Game ID 15 · `86 00 0f` · **Client → server**

Ask for the current identity and appearance of a remote survivor after
receiving a [movement report](game-013-PlayerUpdateReliable.md).

## Evidence and layout

The second two-player no-Steam capture on 2026-12-22 shows requests in
both clients. Both use a five-byte game body sent with reliable unordered
delivery (record flags `40` hex). The final two bytes are the remote
player's big-endian signed OnlineID, in the range 0 through 1023.

| Observer | Update frame | Request frame | Full request | Remote ConnectedPlayer frame |
| --- | ---: | ---: | --- | ---: |
| Second client | 5833 | 5836 | `86 00 0f 00 00` | 5844 |
| First client | 5930 | 5933 | `86 00 0f 00 04` | 5934 |

The responses contain 835 and 759 bytes respectively. Each datagram also
includes Equip (19) and PlayerRole (304). Neither observer requests its
own ID. The request has no local slot, username or account key.

## Client and server handling

`PlayerPacket.processClient` sends this request when the OnlineID is
unknown or a living remote survivor is added to the current cell's
object list. A client can forget a survivor after more than five seconds
without position updates or after [PlayerTimeout](game-105-PlayerTimeout.md).
The scene also depends on the client's square being loaded.

`PlayerDataRequestPacket` reads an `IDShort`. The reference server resolves
the current online character. For ordinary observers it skips invisible
players and requires that either the simulated or recently reported
position fall within the observer's range. No matching character means
no response. The normal response uses the remote form of
[ConnectedPlayer](game-007-ConnectedPlayer.md). Additional state and injury
updates are separate messages. A client that still knows the OnlineID
can ignore the repeated remote identity.

**UNVERIFIED** — privileged visibility exceptions and the exact behavior
at the boundary of the observer's loaded area in a running client.

[Fixture tests](../../../crates/protocol/tests/movement.rs)
