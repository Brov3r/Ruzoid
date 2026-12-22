# AccessDenied

[Packet index](README.md) · Game ID 102 · `86 00 66` · **Server → client**

Explain why the server refused game admission before disconnecting.

After a rejected [Login](game-001-Login.md), the server sends one UTF reason
string in a reliable unordered record, then disconnects. The client splits
the string at `##` for localization. See `network/PacketTypes` and
`network/packets/service/AccessDeniedPacket`. A transport refusal such as
[Server full](raknet-14-ServerFull.md) occurs earlier and carries no game reason text.

## Reference denial keys

| Condition | Reason text |
| --- | --- |
| Different game version | `ClientVersionMismatch##client##server` |
| Unsupported authentication type | `WrongAuthenticationMethod` |
| Invalid name or case collision | `InvalidUsername` |
| Disallowed non-ASCII name | `NonAsciiCharacters` |
| Missing password | `UserPasswordRequired` |
| Wrong password | `InvalidUsernamePassword` |
| Unlisted user when registration is closed | `UnknownUsername` |
| No login permission | `Banned` or `BannedReason##reason` |
| Account already online | `AlreadyConnected` |
| No player slot | `ServerFull` |
| Excessive measured latency | `Ping` |
| Account limit | `MaxAccountsReached` |
| Overload | `Server is too busy.` |
| Other failure | `AccessDenied` |

The table is derived from the reference code. Individual translations and
failure precedence beyond tested cases remain **UNVERIFIED**. The official
per-user account cap depends on Steam identity. An IP cap on a no-Steam
server would be a separate local policy. Steam, cooperative hosting and
second-factor packets are not established by the two joins.

## Local reference measurements

On 2026-12-21 the unmodified dedicated server reported 42.23.0, Steam
disabled, UDP port 16261 bound to 127.0.0.1. A local peer submitted method
1 requests with a wrong version, invalid name and missing password. A
disposable account registered with a generated credential received the
first region. A fresh request using the same account with a different
synthetic credential received `InvalidUsernamePassword`.

All four replies used `40` (reliable unordered), `86 00 66`, a BE16 UTF-8
byte count and the reason, with no trailing bytes. The local peer extracted
only the four refusal bodies. See the [fixtures](../../../crates/protocol/tests/fixtures/README.md).

See the [stock client results](game-001-Login.md#stock-client-against-the-early-admission-only-server)
for localized messages and the Ruzoid disconnect deadline.

[Fixture tests](../../../crates/protocol/tests/login.rs) · [Reference joins](README.md#evidence-and-units)
