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

Development is focused on **character creation and world loading**. The stock client
has [signed in and received world settings](./docs/protocol/WORLD.md#generated-world-verification-on-2026-12-22)
with Steam disabled. Entry into a playable world is still unverified.

### 📊 Packet coverage

<!-- packet-coverage:start -->
<p><img width="12%" src="./assets/raknet_coverage.svg" alt="RakNet — 20 covered, 4 unverified"><img width="88%" src="./assets/packet_coverage.svg" alt="Vanilla — 13 of 306 covered (4.2%), 293 remaining"></p>

<sub>🟩 At least one variant supported (20 RakNet, 13 vanilla) &nbsp; ⬜ Uncovered (293 vanilla) &nbsp; 🟨 [4 unverified RakNet IDs](./docs/protocol/RAKNET.md#message-coverage)</sub>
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

[📚 Server Guide](./docs/SERVER.md) · [⚙️ Configuration](./server.example.toml) · [🔬 Protocol Notes](./docs/protocol/VERSION.md)

## ⚖️ License

Ruzoid's code, tools and documentation are licensed under the [Apache License 2.0](./LICENSE).

<sub>Ruzoid is unaffiliated with The Indie Stone. This license grants no rights to Project Zomboid code, assets or trademarks.</sub>
