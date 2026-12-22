# Open connection request 2

[Packet index](README.md) · RakNet offline ID 0x07 · `07` · **Client → server**

Confirm the target endpoint and MTU and supply the client GUID.

After [Open connection reply 1](raknet-06-OpenConnectionReply1.md), A3/B5 carry 34 bytes in this order.

| Bytes (inclusive) | Meaning |
| --- | --- |
| 0 | `07` |
| 1–16 | Offline marker |
| 17–23 | Encoded server IPv4 address and UDP port |
| 24–25 | BE u16 MTU in bytes, 1492 in both joins |
| 26–33 | Opaque client GUID reused by [Connection request](raknet-09-ConnectionRequest.md) |

The server returns [Open connection reply 2](raknet-08-OpenConnectionReply2.md). Repeating the request for the same
pending peer repeated that response. Reusing an already connected GUID
elicited [Already connected](raknet-12-AlreadyConnected.md) in the native experiments.

**UNVERIFIED** — endpoint translation outside IPv4 loopback.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments) · [Native experiments](../../../crates/protocol/tests/reliability.rs)
