# RadioPostSilenceEvent

[Packet index](README.md) · Game ID 296 · `86 01 28` · **Server → client**

## Build 42.23.0 reference layout

The server updates radio silence state. GameClient.receiveRadioPostSilence replaces
the local radio flag.

One bool post-silence flag.

Fields follow the three-byte envelope in big-endian order. UTF has a two-byte
length in bytes. Evidence comes from `PacketTypes.PacketType.RadioPostSilenceEvent` and
GameClient.receiveRadioPostSilence.

**UNVERIFIED** — full wire compatibility of the [reference
codec](../../../crates/protocol/src/reference/community.rs). The [synthetic
tests](../../../crates/protocol/tests/reference_community.rs) check framing only and
do not count as capture coverage.
