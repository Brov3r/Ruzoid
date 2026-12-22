# RejectMedicalCheck

[Packet index](README.md) · Game ID 37 · `86 00 25` · **Client → server**

## Reference layout

A client declines a medical request. The server records the response for that requester
and responder.

i16 sender's local player slot and i16 destination online ID. No patient state is
transferred.

Build 42.23.0 sources include `PacketTypes.PacketType.RejectMedicalCheck` and
`RejectMedicalCheckPacket`, with PlayerRequestPacket. Multibyte fields are big-endian.

**UNVERIFIED** on the wire for the variants in the
[synthetic tests](../../../crates/protocol/tests/reference_entities.rs).
The structural codec makes no gameplay decisions.
