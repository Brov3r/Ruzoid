# Connection failed

[Packet index](README.md) · RakNet offline ID 0x11 · `11` · **Server → client**

Signal a failed connection attempt to the native client.

The stock client accepted the injected failure. It also reported failure
locally after exhausting its probes, so a client event alone does not
prove that this packet arrived.

The 25-byte offline payload contains `11`, the 16-byte offline marker
and the eight-byte server GUID. The `failed.bin` fixture is a synthetic
input based on [RakPeer](https://github.com/facebookarchive/RakNet/blob/master/Source/RakPeer.cpp) and accepted by the native client.
**UNVERIFIED** — emission by this server build.

[Fixture tests](../../../crates/protocol/tests/reliability.rs) · [Transport evidence](README.md#reference-experiments)
