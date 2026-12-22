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

**UNVERIFIED** — full command grammar, privileges and errors.

[Sanitized fixture tests](../../../crates/protocol/tests/objects.rs)
