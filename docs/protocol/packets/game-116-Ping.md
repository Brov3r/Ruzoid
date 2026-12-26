# Ping

[Packet index](README.md#game-packets) · Game ID 116 · `86 00 74` · **Both directions**

## Source-derived layout

The game-level status probe elicits a private reply. The client subtracts one from the reported
count, raises its server-ping event and disconnects the probe. The supplied address is private
data.

Fields after the three-byte envelope are big-endian.

The client sends a UTF address string. The server echoes the string followed by i32 current
connection count including this probe and i32 maximum players.

UTF uses a u16 byte count and UTF-8 data.

Build 42.23.0 sources include `PacketTypes.PacketType.Ping`, `GameServer.answerPing,
GameClient.receivePing`.
The [synthetic tests](../../../crates/protocol/tests/reference_items.rs) check this subset offline.
Compatibility of the parsed variants with stock traffic remains **UNVERIFIED**.

## Status probe on Ruzoid

UdpEngine.connected sends this game message instead of Login when
GameClient.askPing is set. The Ping entry in PacketTypes selects
unreliable delivery. GameServer.answerPing includes the probing
connection in the count. GameClient.receivePing subtracts it before
raising ServerPinged and disconnecting.

Ruzoid accepts one standalone probe after transport confirmation,
before any account reservation. The address is an opaque nonempty
UTF string bounded locally to 255 bytes without controls. It is
echoed only to the same transport and never used for routing or logs.
The count includes confirmed transports only. A probed connection
cannot subsequently log in and expires at the existing login deadline.
No gameplay action or account work is involved. A [synthetic UDP
probe](../SOLO.md#standalone-package) received the expected counts
from the packaged executable. A stock browser probe against this
handler remains **UNVERIFIED**.
