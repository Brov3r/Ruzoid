# FactionInvite

[Packet index](README.md#two-player-observations) · Game ID 245 · `86 00 f5` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 1 | 28 | 1 | R | 36846 | 36846 |
| N | Server | 1 | 28 | 1 | R | 36851 | 36851 |

Reference: `PacketTypes.PacketType.FactionInvite` and `FactionInvitePacket`. Observed sizes are samples, not protocol limits.

## Invitation

N36846 and N36851 are the client request and targeted server invitation,
both 28 bytes. Three UTF fields in order carry the faction title, inviting
host and intended recipient. A UTF field is a nonnegative big-endian i16
byte count followed by that many UTF-8 bytes. The reference combines
`FactionId` and `Invite` in this order.

Only the owner or a privileged session can invite an eligible player.
Keep an outstanding invitation for [acceptance](game-246-FactionAccept.md).
A decoded host string alone grants no permission.

The recipient client raises `ReceiveFactionInvite` with these three
values. `FactionInvitePacket.processServer` checks ownership and rejects
existing members. Ruzoid requires an online owner and recipient with
distinct authenticated accounts, a committed group and an exact match
to the host, title and recipient. One outstanding invitation per
session pair is allowed. Either departure invalidates it. A duplicate,
forged or cancelled invitation produces no notification. The recipient
alone receives 245 reliably. Live client handling of a stale invitation
after reconnect is **UNVERIFIED**.

[Sanitized fixture tests](../../../crates/protocol/tests/social.rs)
