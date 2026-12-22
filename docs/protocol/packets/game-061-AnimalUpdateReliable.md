# AnimalUpdateReliable

[Packet index](README.md#two-player-observations) · Game ID 61 · `86 00 3d` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 2 | 15 | 1 | R | 10919 | 10938 |
| M | Server | 11 | 60 | 1 | R | 12147 | 16825 |
| N | Client | 7 | 13 | 1 | R | 4354 | 4580 |
| N | Server | 6 | 60–66 | 2 | R | 676 | 5612 |

Reference: `PacketTypes.PacketType.AnimalUpdateReliable` and `AnimalUpdateReliablePacket`. Observed sizes are samples, not protocol limits.

## Interpretation

Exchange reliable animal updates. AnimalUpdatePacket distinguishes removal, requests and state transfers. Counted short IDs identify the animals. Full data can include a byte length and serialized animal state. The receiving peer maintains its local animals.

**UNVERIFIED** — Direction-specific list combinations, species data and full animal saves.
