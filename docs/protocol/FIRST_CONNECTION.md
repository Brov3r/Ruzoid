# First connection plan

The first milestone is a repeatable local connection in which the stock
[target client](VERSION.md) accepts Ruzoid's transport and attempts game login.
Record the last confirmed step separately for the official server and Ruzoid.
Login acceptance, Steam support and entering a world are separate milestones.

The [two official reference joins](packets/README.md) establish the transport-to-login
transition. Historical runs verified [transport acceptance](packets/README.md#live-transport-evidence),
[Login responses](packets/game-001-Login.md) and [profile enumeration](packets/game-004-LoadPlayerProfile.md) using
isolated samples. The [persistent server](../SERVER.md) builds the world
messages from its own definitions. Both [standalone joins](packets/game-004-LoadPlayerProfile.md#standalone-rust-verification-on-2026-12-22)
reached the client's [PlayerConnect request](packets/game-006-PlayerConnect.md).
A [later client check](packets/game-007-ConnectedPlayer.md#stock-client-verification)
exercised the reply, walking and rejoining at the saved location.

## What we know

The following observations come from the read-only Java reference under
`.decompiled/zombie/`. They identify places to correlate with logs and captures.

| Reference | What to check during a reference run |
| --- | --- |
| `gameStates/MainScreenState.java` and `network/GameServer.java` | Both parse `-nosteam`. Check the effective mode on both sides. |
| `network/ServerOptions.java` and `network/GameServer.java` | The defaults for `DefaultPort` and `UDPPort` are 16261 and 16262. Check the actual bound ports for the selected mode. |
| `core/raknet/RakNetPeerInterface.java` | Native methods handle connection, send and receive. The Java interface does not specify the UDP framing. |
| `core/raknet/UdpEngine.java` | The client has different paths for status requests and normal joins. Look for `connection-request-accepted` and a subsequent `send-packet` login event on a normal direct join. |

See [transport experiments](packets/raknet-Data.md) for loss, MTU and refusal evidence.
**UNVERIFIED** — Steam behavior. A value seen after native processing cannot by itself identify a byte on
the wire.

## 1. Prepare the local reference

Follow the [no-Steam capture runbook](CAPTURE.md) for the installed tools,
isolated launches, capture commands and acceptance checks.

- Use the [Windows x64 Wireshark installer](https://www.wireshark.org/download.html).
  Include [TShark and Npcap](https://www.wireshark.org/docs/wsug_html_chunked/ChBuildInstallWinInstall.html).
  Use [Dumpcap](https://www.wireshark.org/docs/man-pages/dumpcap.html) for short
  captures and TShark for repeatable comparisons. No packet capture library is
  needed in the server.
- Verify that `dumpcap -D` lists the [Npcap loopback interface](https://npcap.com/guide/npcap-devguide.html).
  Use the installed executable's full path if the tools are absent from PATH.
- For the first experiment, use the built-in `-nosteam` option on both sides,
  a separate local test profile, no mods, and disposable test credentials.
  Keep existing saves and installation files untouched. Verify that the server
  is ready and the test stays on loopback. Keep Steam-enabled testing separate.

## 2. Establish the official baseline

1. Check both versions, mode, listening ports and log timestamps. Restrict
   capture to the local test and the confirmed ports. For example, if both
   defaults apply, the capture filter is `udp and (port 16261 or port 16262)`.
2. Record a status query separately from an actual join. Repeat the same join
   twice, disconnecting cleanly between runs. Record the furthest visible client
   state and the corresponding log events on both sides.
3. Keep raw PCAPNG files and private logs in ignored `captures/` subdirectories.
   Compare relative times, directions, lengths and repeated exchanges. Treat
   changing bytes as unknown until controlled runs explain them.
4. Document only evidenced behavior, with the run label, frame numbers and
   corresponding log events. Use `UNVERIFIED` for remaining questions. Never
   include credentials, tickets, addresses or Steam IDs in shared notes.

**Exit criterion.** Two successful reference joins show the same transition
from transport setup to a login attempt. If they do not, isolate the first
divergence before implementing the exchange.

## 3. Implement one verified exchange at a time

1. Choose the smallest reproducible exchange from the captures. Write its
   [packet page](packets/README.md) first. Extract minimal sanitized bytes under the owning
   package's `tests/fixtures/` and record their provenance and redactions.
2. Extend the codec in `protocol`. Test decoding and encoding
   against reference bytes, including truncation and oversize checks on input.
   Use checked slices and explicit conversions. Use
   [thiserror](https://docs.rs/thiserror/latest/thiserror/) for typed failures.
3. Implement the necessary RakNet subset in Ruzoid. Keep pure wire codecs in
   `protocol` and transport state in `net`. Existing implementations may inspire
   design ideas only. Never import or copy them. Use the paired captures and
   target client behavior to decide which features are necessary.
4. Drive `net::Session` from the binary. Use
   [Tokio UDP](https://docs.rs/tokio/latest/tokio/net/struct.UdpSocket.html)
   where socket ownership is required, with session timeouts and bounded queues.
   Keep startup, wiring and `anyhow` error context in `server`. Use
   [bytes](https://docs.rs/bytes/latest/bytes/) when buffers need shared ownership.
5. Compare a local Ruzoid run with the official trace. Require client-side
   evidence of transport acceptance and a login attempt, plus the corresponding
   inbound exchange on Ruzoid. Record the first difference without logging
   authentication data. A successful status query alone does not meet the goal.

## 4. Extend compatibility

Check [world entry](packets/game-007-ConnectedPlayer.md) separately for a newly created character
and a returning one. Record the server's delivery receipt, whether the
client leaves its wait for an online ID and whether the player can control
the character. Check a nonempty [welcome message](packets/game-269-InitPlayerChat.md) in the client.
Confirm that disconnecting releases the world membership before reconnecting.
The `world` tick loop owns membership and elapsed time. It communicates
through [bounded channels](https://docs.rs/tokio/latest/tokio/sync/mpsc/).
Repeat the compatibility checks in Steam mode before claiming Steam support.
