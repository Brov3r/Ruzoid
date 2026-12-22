<div align="center">
    <img align="middle" alt="" width="34%" src="./assets/readme_host.svg" /><img align="middle" alt="Ruzoid zombie crab" width="7%" src="./assets/ruzoid-logo.png" /><img align="middle" alt="Ruzoid" width="59%" src="./assets/readme_wordmark.svg" /><br />
    <img align="top" alt="Project Zomboid • Dedicated Server" width="31%" src="./assets/readme_subtitle.svg" />
</div>

<p align="center">
    <a href="https://github.com/Brov3r/Ruzoid/actions/workflows/ci.yml"><img alt="Rust CI" src="https://img.shields.io/github/actions/workflow/status/Brov3r/Ruzoid/ci.yml?branch=main&amp;label=build"></a>
    <a href="https://github.com/Brov3r/Ruzoid/actions/workflows/codeql.yml"><img alt="CodeQL" src="https://img.shields.io/github/actions/workflow/status/Brov3r/Ruzoid/codeql.yml?branch=main&amp;label=CodeQL"></a>
    <a href="./docs/protocol/VERSION.md"><img alt="Target: Project Zomboid Build 42.23.0" src="https://img.shields.io/badge/Project_Zomboid-B42.23.0-blue"></a>
    <a href="./Cargo.toml"><img alt="Rust edition 2024" src="https://img.shields.io/badge/Rust-2024-e66b38?logo=rust&logoColor=white"></a>
    <a href="./docs/SERVER.md#login-boundary"><img alt="Status: Early development" src="https://img.shields.io/badge/Status-Early_development-yellow"></a>
    <a href="./LICENSE"><img alt="License: Apache 2.0" src="https://img.shields.io/badge/License-Apache_2.0-2da44e"></a>
</p>

**Ruzoid** is a dedicated server written from scratch in Rust for the unmodified Project Zomboid Build 42 client.

<sub>🤖 Ruzoid is developed with the help of AI tools.</sub>

## 🚧 Current Status

The stock no-Steam client [created and restored a character](./docs/protocol/packets/game-004-LoadPlayerProfile.md#standalone-rust-verification-on-2026-12-22)
across a server restart. The client also [entered the world](./docs/protocol/packets/game-007-ConnectedPlayer.md#stock-client-verification)
and returned to the last saved location after walking outside and restarting both processes.
Ruzoid supports initial lighting and the welcome message.
[Two stock clients](./docs/protocol/packets/game-007-ConnectedPlayer.md#two-stock-clients-on-ruzoid)
saw [nearby survivors](./docs/SERVER.md#nearby-survivors) walk, leave
and rejoin. Two players exchanged chat and animation events. Automated
tests cover [garment removal and floor drops](./docs/SERVER.md#inventory-and-items-on-the-floor)
through SQLite and RakNet. The updated item flow still needs a stock client check.

### 📊 Packet coverage

[Registry audit](./docs/protocol/REGISTRY.md) · [Game packets](./docs/protocol/packets/README.md#game-packets) · [RakNet messages](./docs/protocol/packets/README.md#raknet-messages) · [Transport framing](./docs/protocol/packets/README.md#framing)

<!-- packet-coverage:start -->
<p><img width="12%" src="./assets/raknet_coverage.svg" alt="RakNet — 21 covered, 3 unverified"><img width="88%" src="./assets/packet_coverage.svg" alt="Vanilla — 102 of 306 covered (33.3%), 204 remaining"></p>

<sub>🟩 At least one variant supported (21 RakNet, 102 vanilla) &nbsp; ⬜ Uncovered (204 vanilla) &nbsp; 🟨 [3 unverified RakNet IDs](./docs/protocol/packets/README.md#message-coverage)</sub>
<!-- packet-coverage:end -->

## ✨ Features

* Host your own server without modifying the game client.
* Control who can join your server.
* Choose where survivors spawn.

## 🚀 Quick Start

Run this command from the repository root.

```sh
cargo run -p server
```

[📚 Server Guide](./docs/SERVER.md) · [Server events](./docs/EVENTS.md) · [⚙️ Configuration](./server.example.toml) · [🔬 Protocol Notes](./docs/protocol/VERSION.md)

## ⚖️ License

Ruzoid's code, tools and documentation are licensed under the [Apache License 2.0](./LICENSE).

<sub>Ruzoid is unaffiliated with The Indie Stone. This license grants no rights to Project Zomboid code, assets or trademarks.</sub>
