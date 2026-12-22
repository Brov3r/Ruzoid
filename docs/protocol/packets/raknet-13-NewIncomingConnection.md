# New incoming connection

[Packet index](README.md) · RakNet connected ID 0x13 · `13` · **Client → server**

Confirm transport acceptance by returning the server time token.

In A8/B11 the first ordered record carries this 94-byte body at UDP
offset 14. After `13` come the seven-byte server endpoint from Request 2,
ten seven-byte address slots, the eight-byte server token from
[Connection accepted](raknet-10-ConnectionAccepted.md) and an eight-byte client time. Slots begin with `04`.
The server echo occupies UDP offsets 92–99 and the client reading 100–107.

Ruzoid checks the echo against the pending acceptance before allowing
game traffic. In both joins [Voice request](raknet-2c-VoiceRequest.md) and [Login](game-001-Login.md) follow in
the same datagram. The transport confirmation alone grants no account access.

| Record start | Body start | Body bytes | Observed inner message |
| ---: | ---: | ---: | --- |
| 4 | 14 | 94 | `13` New Incoming Connection |
| 108 | 118 | 5 | `2c` voice connection control |
| 123 | 133 | 86 | `86 00 01` game Login, includes the target build string |

The first server `2d` voice reply is in A19/B21. The Login body contains
private fields. Never include these datagrams in fixtures. A symbolic name
does not identify the entire outer datagram.

**UNVERIFIED** — individual slot meanings and the client clock representation.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments)
