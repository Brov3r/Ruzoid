# Open connection reply 2

[Packet index](README.md) · RakNet offline ID 0x08 · `08` · **Server → client**

Confirm the observed client endpoint and finish offline negotiation.

The server answers [Open connection request 2](raknet-07-OpenConnectionRequest2.md) in A4/B6 with 35 bytes.

| Bytes (inclusive) | Meaning |
| --- | --- |
| 0 | `08` |
| 1–16 | Offline marker |
| 17–24 | Same opaque server GUID as Reply 1 |
| 25–31 | Encoded client IPv4 address and UDP port |
| 32–33 | Confirmed MTU in bytes, BE u16, 1492 here |
| 34 | Final flag, zero in both samples |

The client then sends [Connection request](raknet-09-ConnectionRequest.md) inside the first data datagram.
The client endpoint reappears in [Connection accepted](raknet-10-ConnectionAccepted.md). **UNVERIFIED** — a nonzero
final flag and endpoint translation outside loopback.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments) · [Native experiments](../../../crates/protocol/tests/reliability.rs)
