# Connected pong

[Packet index](README.md) · RakNet connected ID 0x03 · `03` · **Both directions**

Return the connected ping token and a reading from the responding peer.

Upon [Connected ping](raknet-00-ConnectedPing.md), the responder sends 17 bytes. After `03`, bytes 1–8
echo the probe and bytes 9–16 carry the responder's opaque time.
The sender can correlate the first field with its outstanding probe.
A13 carries a pong and a separate ping. A15 and B15 also carry pongs.

**UNVERIFIED** — the native clock representation and how the peer uses the second reading.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments)
