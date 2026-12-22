# Open connection reply 1

[Packet index](README.md) · RakNet offline ID 0x06 · `06` · **Server → client**

Offer the server identifier and MTU for the second probe.

In A2/B4 the server answers [Open connection request 1](raknet-05-OpenConnectionRequest1.md) with 28 bytes. The client
uses the offered MTU in [Open connection request 2](raknet-07-OpenConnectionRequest2.md). The two replies differ only in
their GUID bytes. Offsets below are inclusive.

| Message | Offset | Bytes | Observed contents |
| --- | --- | ---: | --- |
| Reply 1 | 0 | 1 | `06` |
| | 1–16 | 16 | `M` |
| | 17–24 | 8 | Opaque server GUID bytes, reused in Reply 2 |
| | 25 | 1 | `00` in the observed no-security layout |
| | 26–27 | 2 | `05 d4`, BE 1,492, repeated in Request 2 and Reply 2 |

The medium-MTU experiment also preserves the selected size. The GUID
reappears in [Open connection reply 2](raknet-08-OpenConnectionReply2.md). **UNVERIFIED** — other security layouts and
how the server chooses an MTU outside the tested probes.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments) · [Native experiments](../../../crates/protocol/tests/reliability.rs)
