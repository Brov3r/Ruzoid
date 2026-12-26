# FactionChangeOwner

[Packet index](README.md) · Game ID 248 · `86 00 f8` · **Client → server**

## Build 42.23.0 reference layout

An owner or moderator requests a transfer. The server checks eligibility, retains
the former owner as a member, broadcasts [FactionSync](game-253-FactionSync.md) and
updates chat.

UTF faction name and UTF proposed owner through FactionPlayer and FactionId.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.FactionChangeOwner` and
FactionChangeOwnerPacket.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.

## Ruzoid delivery

Ruzoid admits a transfer only from the current owner to a different
online member of that group. The receiver must still be admitted at
handoff to storage. Ruzoid has no additional survival-day requirement.
FactionChangeOwnerPacket.isConsistent can also accept an unaffiliated
player in the reference implementation. That variant is outside this path.

Following Faction.setOwner and FactionChangeOwnerPacket.processServer,
the former owner becomes the last ordinary member. Existing members
keep the same chat channel. One transaction moves the tag, title and
ordered roster, then the tick announces [the snapshot](game-253-FactionSync.md).
Failure leaves the prior owner in control.

**UNVERIFIED** with a live client for this transition.
