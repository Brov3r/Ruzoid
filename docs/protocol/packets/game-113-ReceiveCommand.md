# ReceiveCommand

[Packet index](README.md#two-player-observations) · Game ID 113 · `86 00 71` · **Client → server**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| N | Client | 6 | 15–44 | 5 | RO-0 | 5818 | 47384 |

Reference: `PacketTypes.PacketType.ReceiveCommand`. Observed sizes are samples, not protocol limits.

## Interpretation

Submit a server command. A UTF command string follows the game header. GameServer.receiveReceiveCommand dispatches it in the sender's authenticated context. Commands can cause other packets such as [teleport](game-223-Teleport.md). Never persist command text as a fixture.

The six requests in N5818, N14327, N43038, N43479, N43778 and N47384
use a nonnegative i16 UTF-8 byte count followed by a leading slash and
the input. The Ruzoid decoder limits the field to 2048 bytes and returns
a borrowed string. It performs no execution, authorization or logging.
The fixture retains framing and the slash only. Punctuation replaces all
command text.

## Private information requests

The six N requests precede the six server notices listed under
[ChatMessageToPlayer](game-273-ChatMessageToPlayer.md). The reference
`GameServer.receiveReceiveCommand` routes ordinary replies through the
connection-specific overload of `ChatServer.sendMessageToServerChat`.
The original command strings are intentionally absent from the fixtures.

Ruzoid accepts exactly `/help` and `/version` from confirmed members.
These are local, read-only commands. The first names the available commands
and the second identifies the server package and target game version.
`HelpCommand` requires `LoginOnServer`, the capability of the ordinary
[user role](game-304-PlayerRole.md). `PlayersCommand` requires
`SeePlayersConnected`, which this role lacks. All other well-formed
requests, including `/players` and commands with arguments, receive the
same private refusal without reflecting the input or exposing a roster.

Commands share the chat rate limit. Only a permitted command reaches the
[event manager](../../EVENTS.md), with no text or editable parameters.
Cancellation suppresses the reply. A full or closed recipient queue fails
the operation without waiting. Malformed or throttled input gets no reply.

**UNVERIFIED** — stock client display of these local responses, full
reference grammar, additional privileges and error wording.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
