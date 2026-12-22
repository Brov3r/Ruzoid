# PlayerConnectedToChat

[Packet index](README.md) · Game ID 277 · `86 01 15` · **Server → client**

Mark chat initialization complete before the local player arrives.

`PlayerConnectedToChat` has no payload. `GameClient` changes the
chat manager to its working stage.

The server sends this after [AddChatTab](game-275-AddChatTab.md) in the reduced sequence.
The welcome text comes from the public options when the client processes
[ConnectedPlayer](game-007-ConnectedPlayer.md). This packet carries neither text nor a player ID.

## Capture evidence

The server sent identical bodies in A696 and B586 with flag `40`
(reliable unordered). Ranges are half-open UDP payload offsets in bytes.

| Message | Ordinal | A696 | B586 | Bytes |
| --- | ---: | --- | --- | ---: |
| PlayerConnectedToChat | 277 | [453, 456) | [489, 492) | 3 |

See the [initial chat sequence](game-269-InitPlayerChat.md#initial-chat-sequence) for delivery order and verification limits.

[Fixture tests](../../../crates/protocol/tests/welcome.rs) · [Reference joins](README.md#evidence-and-units)
