# ForageRequestZone

[Packet index](README.md) · Game ID 30 · `86 00 1e` · **Client → server**

## Reference layout

A searching client requests a foraging zone through
`LuaManager.sendForageRequestZone`. The client declaration specifies reliable
delivery. `ForageRequestZonePacket` writes two fields after the game envelope.

| Offset | Field | Meaning |
| ---: | --- | --- |
| 3 | i16 | Local player slot on the sending connection |
| 5 | UTF | Two-byte length followed by the selected search focus in UTF-8 |

`ConnectionPlayer.parse` resolves that slot using the receiving connection.
The packet checks the resulting player and raises `OnForageRequestZone`
with that player and focus. No coordinates or zone contents are supplied
by the request. The packet class defines no direct reply.

Build 42.23.0 sources include `PacketTypes.PacketType.ForageRequestZone` and
`ForageRequestZonePacket`. Multibyte fields are big-endian.

Solo diagnostics reported 11-byte requests without retaining complete
envelopes. **UNVERIFIED** — actual focus values, zone selection, any
subsequent updates and the wire layout of the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
