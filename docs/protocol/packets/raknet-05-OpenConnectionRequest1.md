# Open connection request 1

[Packet index](README.md) · RakNet offline ID 0x05 · `05` · **Client → server**

Probe an IPv4 path size and advertise the RakNet protocol byte.

A1/B3 begin the join. The server returns [Open connection reply 1](raknet-06-OpenConnectionReply1.md) for the supported
probe. An incompatible protocol produced [Incompatible protocol](raknet-19-IncompatibleProtocol.md). The offsets below
are inclusive for the largest observed probe.

| Message | Offset | Bytes | Observed contents |
| --- | --- | ---: | --- |
| Request 1 | 0 | 1 | `05` |
| | 1–16 | 16 | `M` |
| | 17 | 1 | `06`, RakNet protocol byte, distinct from the game build |
| | 18–1463 | 1,446 | All zero padding |

For these IPv4 probes, 1,464 payload bytes + 8 UDP bytes + 20 IPv4 bytes
equals the observed 1,492 MTU value. This does not establish a general MTU
negotiation algorithm. No numeric byte order is assumed for GUIDs.

Without replies the client tried MTUs 1,492, 1,200 and 576 in that order
(Request 1 length MTU minus 28). Both replies and Request 2 carry the
same negotiated BE16. Repeating Request 1 yielded Reply 1. Repeating
Request 2 for the same pending peer yielded Reply 2.

**Ruzoid policy.** Accept exactly one complete payload of the matching size
and layout. Reject unsupported IDs, markers, protocol bytes, padding, security
flags and MTU values. Always check the size first. Preserve all eight caller-supplied
GUID bytes. No socket I/O, allocation, session creation, GUID generation or automatic
response happens in this codec. See [fixture provenance](../../../crates/protocol/tests/fixtures/README.md).

**UNVERIFIED** — nonzero padding, other security modes, IPv6 and Steam transport.
See [reliability experiments](raknet-Data.md) for the other MTUs and failure responses. A
decoder rejection describes our supported subset, not an observed server rejection.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments) · [Native experiments](../../../crates/protocol/tests/reliability.rs)
