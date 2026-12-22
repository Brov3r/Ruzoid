# Disconnect

[Packet index](README.md) · RakNet connected ID 0x15 · `15` · **Both directions**

Close a transport explicitly on client exit or server kick.

The entire body is `15`. The client sent it last in A1677/B929.
The server acknowledged the containing datagrams in A1678/B930 and
logged the disconnection. In the native kick experiment the server
sent this control reliable ordered on channel zero and retried it.
Neither direction carried a text reason.

The receiver observes a disconnect. Silence instead led to local event
`16` in the multi-peer experiment. [Voice channel close](raknet-2e-VoiceChannelClose.md) closes only voice.
**UNVERIFIED** — remote notification messages for other connected peers.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments) · [Native experiments](../../../crates/protocol/tests/reliability.rs)
