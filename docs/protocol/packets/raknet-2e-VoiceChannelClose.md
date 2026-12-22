# Voice channel close

[Packet index](README.md) · RakNet connected ID 0x2e · `2e` · **Client → server**

Close the voice channel while keeping the transport connected.

Calling `RakVoice.CloseVoiceChannel` on each client produced exactly
eight body bits, `2e`, with flag `60` on channel zero. The server delivered
a one-byte close event each time. Closing voice left the transport
connected. Two additional clients in the first experiment also sent
the single-byte close with voice enabled on the server.

The body has no channel number or reason. See the [multi-peer experiment](README.md#multi-peer-transport-and-voice)
for reopen checks. **UNVERIFIED** — live audio behavior during closure.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments)
