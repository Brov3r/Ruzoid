# Connection request

[Packet index](README.md) · RakNet connected ID 0x09 · `09` · **Client → server**

Request connected transport admission and supply any transport password.

A5/B7 carry a reliable unordered 144-bit body at UDP offset 10.
After `09` come the eight-byte client GUID from [Open connection request 2](raknet-07-OpenConnectionRequest2.md), eight
opaque request time bytes and a zero security flag. The two joins used
no transport password. In the native experiment a nonempty password
followed the flag directly without a length prefix.

Ruzoid checks the GUID against the pending peer. The server echoes the
request time in [Connection accepted](raknet-10-ConnectionAccepted.md) on acceptance. A credential mismatch produced
[Invalid password](raknet-18-InvalidPassword.md). Game [Login](game-001-Login.md) happens separately. **UNVERIFIED** — native
time representation and other security modes.

## Password boundary

The read-only `UdpEngine` delegates the transport password to `PZcrypt`.
An empty string stays empty. For a nonempty string both endpoints use
bcrypt version 2a, cost 12 and the same fixed protocol salt. An isolated
call to the installed `PZcrypt.hash` with synthetic input `ruzoid-test`
provided the comparison vector in the server settings tests. The resulting
60 ASCII bytes act as a reusable secret on this unencrypted transport.
Never log or store them as an account password. End-to-end entry through
the stock password UI remains **UNVERIFIED**.

[Fixture tests](../../../crates/protocol/tests/transport.rs) · [Transport evidence](README.md#reference-experiments) · [Native experiments](../../../crates/protocol/tests/reliability.rs)
