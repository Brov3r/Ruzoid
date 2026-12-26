# FactionAccept

[Packet index](README.md#two-player-observations) · Game ID 246 · `86 00 f6` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 29 | 1 | R | 37260 | 37260 |
| N | Server | 2 | 29 | 1 | R | 37262 | 37263 |

Reference: `PacketTypes.PacketType.FactionAccept` and `FactionAcceptPacket`. Observed sizes are samples, not protocol limits.

## Accepting an invitation

The [invitation](game-245-FactionInvite.md) fields are followed by one
boolean byte. N37260 and N37262–37263 carry acceptance (true), 29 bytes
each. The server verifies the recipient and the pending invitation before
changing membership. The same two server frames include
[FactionSync](game-253-FactionSync.md). N37263 also joins the new member
to the faction chat.

`FactionAcceptPacket.processServer` checks the accepting user, removes
the invitation, publishes the roster and broadcasts the reply. The
client adds the player and raises `AcceptedFactionInvite`. Ruzoid binds
the proposal to both active generations and serializes changes to one
group until the SQLite result. The authenticated recipient enters only
one group per reset. Departure before handoff cancels the proposal.
Once submitted, the transaction belongs to the account. A committed
acceptance consumes outstanding invitations to that player. The next
snapshot includes the new member and their [faction channel](game-270-PlayerJoinChat.md)
becomes available. Rejected changes cannot create channel access.

**UNVERIFIED** — refusal on the wire. The decoder only accepts the
observed positive branch.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
