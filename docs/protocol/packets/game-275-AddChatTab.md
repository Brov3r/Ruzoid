# AddChatTab

[Packet index](README.md) · Game ID 275 · `86 01 13` · **Server → client**

Enable a chat tab after joining its channel.

`AddChatTab` contains i16 tab 0. Enabling an already active tab is
idempotent on this client.

In the captured sequence [PlayerJoinChat](game-270-PlayerJoinChat.md) has just joined the server
channel. The tab number refers to a declaration in [InitPlayerChat](game-269-InitPlayerChat.md).
**UNVERIFIED** — the effect of an undeclared tab number.

## Capture evidence

The server sent identical bodies in A696 and B586 with flag `40`
(reliable unordered). Ranges are half-open UDP payload offsets in bytes.

| Message | Ordinal | A696 | B586 | Bytes |
| --- | ---: | --- | --- | ---: |
| AddChatTab after that channel | 275 | [219, 224) | [251, 256) | 5 |

N5504 and N5506 each contain a private membership followed by the same
five bytes for main tab zero on reliable unordered delivery. Ruzoid reserves
two service slots for each participant before creating the conversation.

N35975 also activates the main tab for the [faction founder](game-252-FactionCreate.md).
Ruzoid activates this tab on a new faction channel membership. A tag
change reuses the existing membership and does not reopen the tab.
See the [initial chat sequence](game-269-InitPlayerChat.md#initial-chat-sequence) for delivery order and verification limits.

[Fixture tests](../../../crates/protocol/tests/welcome.rs) · [Reference joins](README.md#evidence-and-units)
