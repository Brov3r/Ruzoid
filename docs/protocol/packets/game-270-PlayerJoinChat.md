# PlayerJoinChat

[Packet index](README.md) · Game ID 270 · `86 01 0e` · **Server → client**

Join a text channel, including the server channel used for the welcome notice.

`PlayerJoinChat` starts with i32 type 8 (`ChatType.server`), i16 tab
0, i32 channel ID 5 and a true custom-settings flag. `ChatBase`
consumes the channel ID, flag and settings. The `ServerChat`
constructor then applies its defaults. The channel ID is separate
from both the channel type and the local player's online ID.

The 42 settings bytes, starting at offset 14 of the server join body,
match `ChatSettings.pack` and its reader. The unique flag is true,
followed by four f32 color components (0, 128/255, 1, 1) and the font
name `Dialogue`. Ten flags control bold text, images, icons, colors,
fonts, BBCode, equal line heights, author, timestamp and title.
Only bold text, colors and the title are enabled. The f32 range is
−1. A false final flag omits a separate zombie attraction range.

The local-player branch of `ConnectedPacket.parse` reads
`ServerWelcomeMessage` from the [public options](game-043-RequestData.md). When the
value is nonempty, `ChatManager.showWelcomeMessage` uses its server
channel to show that text once. The channel must exist before the
client processes its own `ConnectedPlayer`. There is no separate
chat message containing the welcome text in this path.

## Other channel settings

N4122 supplies the initial channel types below. A type is a `ChatType`
value. The i32 channel ID is assigned independently by the server.
The main tab is 0, the administrator tab is 1. Each observed channel
uses custom settings with the same font. Only the faction channel
clears the unique flag.

| Channel | Type | Example ID | Tab | Range / zombie attraction | Frame | Bytes |
| --- | ---: | ---: | ---: | --- | --- | ---: |
| General | 0 | 0 | 0 | −1 / omitted | N4122 | 56 |
| Say | 2 | 1 | 0 | 30 / 15 | N4122 | 60 |
| Shout | 3 | 2 | 0 | 60 / −1 | N4122 | 60 |
| Radio | 6 | 3 | 0 | −1 / omitted | N4122 | 56 |
| Admin | 7 | 4 | 1 | −1 / omitted | N4122 | 56 |
| Server | 8 | 5 | 0 | −1 / omitted | N4122 | 56 |
| Whisper | 1 | 6 | 0 | −1 / omitted | N5504, N5506 | 74 |
| Faction | 4 | 7 | 0 | −1 / omitted | N35975, N37263 | 56 |

`WhisperChat.packChat` appends two participant names as i16-length
UTF-8 fields. Join both members before dispatching a private message.
The server controls channel membership and administrator access.
[ChatMessageFromPlayer](game-272-ChatMessageFromPlayer.md) and
[ChatMessageToPlayer](game-273-ChatMessageToPlayer.md) depend on this
mapping for suffix selection. See [channel fixture tests](../../../crates/protocol/tests/social.rs).

**UNVERIFIED** — safehouse channels and joins with custom settings disabled.

## Capture evidence

The server sent identical bodies in A696 and B586 with flag `40`
(reliable unordered). Ranges are half-open UDP payload offsets in bytes.

| Message | Ordinal | A696 | B586 | Bytes |
| --- | ---: | --- | --- | ---: |
| PlayerJoinChat, server channel | 270 | [157, 213) | [189, 245) | 56 |

The founding account also receives the faction channel in N35975. See
[creation](game-252-FactionCreate.md) and the [initial chat sequence](game-269-InitPlayerChat.md#initial-chat-sequence).

N37263 joins the [accepted member](game-246-FactionAccept.md) to that
same channel. Ruzoid assigns one channel per faction for the server
lifetime. Only a committed member may use its ID, including on reconnect.

[Fixture tests](../../../crates/protocol/tests/welcome.rs) · [Reference joins](README.md#evidence-and-units)
