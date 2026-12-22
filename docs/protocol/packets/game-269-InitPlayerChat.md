# InitPlayerChat

[Packet index](README.md) · Game ID 269 · `86 01 0d` · **Server → client**

Reset chat membership and declare the available tabs.

`InitPlayerChat` starts with i16 count 2. Each tab has an i16 number
and a translation key. Tab 1 is the administration tab and tab 0 is
the main tab, in that order. `ChatManager.processInitPlayerChatPacket`
clears any earlier membership, enables tab 0 and gives it focus.
Declaring tab 1 grants no administrator membership.

Each translation key is a UTF string. [PlayerJoinChat](game-270-PlayerJoinChat.md) supplies the
server channel after the tab definitions.

## Capture evidence

The server sent identical bodies in A696 and B586 with flag `40`
(reliable unordered). Ranges are half-open UDP payload offsets in bytes.

| Message | Ordinal | A696 | B586 | Bytes |
| --- | ---: | --- | --- | ---: |
| InitPlayerChat | 269 | [10, 74) | [46, 110) | 64 |

## Initial chat sequence

InitPlayerChat → [PlayerJoinChat](game-270-PlayerJoinChat.md) → [AddChatTab](game-275-AddChatTab.md) → [PlayerConnectedToChat](game-277-PlayerConnectedToChat.md) → [ConnectedPlayer](game-007-ConnectedPlayer.md).

Both datagrams contain additional default channel memberships with
different relative positions. The local `ConnectedPlayer` follows in
A697 and later in B586. Ruzoid emits only the server channel during
entry. The four messages must preserve their order before the local
player reply. When each message is sent in its own datagram, reliable
ordered channel zero can enforce this dependency across datagrams.
That delivery choice is a local policy.

The `welcome-*.bin` fixtures retain only the four public control
envelopes from the ranges above. They contain no chat text, account
names or network addresses. The encoder builds each envelope from
typed fields and client translation keys without reading fixtures.

The stock 42.23.0 client displayed the configured nonempty greeting
in the chat panel on loopback with Ruzoid on 2026-12-22.
Player messaging, radio, whispers, moderation and other
channel memberships are outside the initial server notice exchange.

[Fixture tests](../../../crates/protocol/tests/welcome.rs) · [Reference joins](README.md#evidence-and-units)
