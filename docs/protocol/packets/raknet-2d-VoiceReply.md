# Voice reply

[Packet index](README.md) · RakNet connected ID 0x2d · `2d` · **Server → client**

Return the server’s voice channel settings to the requesting peer.

After [Voice request](raknet-2c-VoiceRequest.md), A19/B21 contain a 33-byte reply. The client gets
the voice configuration independently of game admission. The sanitized
join fixture zeroes its 32 settings bytes. Use `voice-disabled-body.bin`
for the actual disabled settings.

The second [multi-peer experiment](README.md#multi-peer-transport-and-voice) used `RakVoice.RVInitServer` with voice disabled
and the parameters from `VoiceManager.InitVMServer` and `ServerOptions`.
All four clients requested a channel with `2c`. Three received a `2d`
record on the wire. All three bodies matched. After the ID there were
five BE i32 values (enabled 0, sample rate 24000, period 20, complexity
5, buffering 8000), two BE f32 values (distances 10 and 100) and BE i32
1 for 3D voice. The first request produced a local `2d` event on the
server. **UNVERIFIED** — why the relay saw no reply for that peer.

**UNVERIFIED** — units of the period, buffering and distance fields in the captured configuration and live audio delivery.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments)
