# Connected ping

[Packet index](README.md) · RakNet connected ID 0x00 · `00` · **Both directions**

Probe a connected peer and supply a token for the round trip.

Either endpoint can send a nine-byte control body during a session.
After `00`, eight opaque bytes identify the probe. Both reliable and
unreliable records carried pings. The peer returns [Connected pong](raknet-03-ConnectedPong.md) with
these exact bytes before its own reading.

A9, A13 and B12 show connected probes. Across the two joins all 74
pongs matched a prior opposite-direction ping. **UNVERIFIED** — the
native clock units, byte order and epoch.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments)
