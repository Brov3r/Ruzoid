# Invalid password

[Packet index](README.md) · RakNet connected ID 0x18 · `18` · **Server → client**

Reject an incorrect transport password before game login.

In the native password experiment a mismatch in [Connection request](raknet-09-ConnectionRequest.md) produced
a reliable control record declaring **nine bits**. Its two storage bytes
are `18 08`. Preserve the bit length. The native client reported an
invalid password. A game account refusal uses [AccessDenied](game-102-AccessDenied.md) later.

**UNVERIFIED** — the meaning of the ninth bit and the unused padding bits.

[Fixture tests](../../../crates/protocol/tests/reliability.rs) · [Transport evidence](README.md#reference-experiments)
