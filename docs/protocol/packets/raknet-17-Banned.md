# Banned

[Packet index](README.md) · RakNet offline ID 0x17 · `17` · **Server → client**

Report a transport ban to the native client.

The stock client recognized the injected ban refusal. The body contains
no free-form explanation. A game-level ban reason can instead travel in
[AccessDenied](game-102-AccessDenied.md) after Login.

The 25-byte offline payload contains `17`, the 16-byte offline marker
and the eight-byte server GUID. The `banned.bin` fixture is a synthetic
input based on [RakPeer](https://github.com/facebookarchive/RakNet/blob/master/Source/RakPeer.cpp) and accepted by the native client.
**UNVERIFIED** — emission by this server build.

[Fixture tests](../../../crates/protocol/tests/reliability.rs) · [Transport evidence](README.md#reference-experiments)
