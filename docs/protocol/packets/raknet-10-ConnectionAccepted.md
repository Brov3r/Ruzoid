# Connection accepted

[Packet index](README.md) · RakNet connected ID 0x10 · `10` · **Server → client**

Assign a transport index and confirm acceptance of the connection request.

A7/B9 carry one ordered 96-byte body at UDP offset 14 in response to
[Connection request](raknet-09-ConnectionRequest.md). The client reports acceptance and sends [New incoming connection](raknet-13-NewIncomingConnection.md).
The following offsets start at the inner ID.

| Bytes (inclusive) | Meaning |
| --- | --- |
| 0 | `10` |
| 1–7 | Client endpoint as in Reply 2 |
| 8–9 | BE u16 system index on the server |
| 10–79 | Ten seven-byte address slots |
| 80–87 | Echo of the eight request bytes |
| 88–95 | Server time token for the client to echo |

## Multi-peer transport and voice

With four clients present, the four `10` acceptances carried `00 00`,
`00 01`, `00 02` and `00 03` in order at body offsets 8–9. The server's
local incoming event reported the matching indices 0 through 3. After
the second client disconnected and rejoined, both its wire value and
the server event returned to 1. Each client's local acceptance event
reported 0. The BE16 system index belongs to the server transport.
It can be reused after disconnect and is independent of the later
game account and character selection.

### Address policy

The acceptance in both traces has two populated address slots using the
server port, followed by eight unspecified IPv4 addresses with port zero.
The [persistent server](../../SERVER.md) advertises its bound address in the
first slot and leaves the rest unspecified. Tokens use session-relative
milliseconds in big-endian order. **UNVERIFIED** — the exact official clock
and how clients use secondary slots.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments)
