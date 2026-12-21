# Project Zomboid compatibility target

The initial reference version is **Build 42.23.0** for both the unmodified client
and the official dedicated server. Historical runs verified [transport acceptance](RAKNET.md#live-transport-evidence),
[Login responses](LOGIN.md) and [queue admission](PROFILE.md) for both
roster variants using isolated samples.

| Evidence checked on 2026-12-21 | Observed value |
| --- | --- |
| Client startup, `Zomboid/console.txt` dated 2026-12-21 | `42.23.0` |
| Server startup, `Zomboid/server-console.txt` dated 2026-12-15 | `42.23.0` |
| Read-only reference, `.decompiled/zombie/core/Core.java`, `gameVersion` | `42.23.0` |
| Local Steam client manifest, app 108600 | Build ID `27379912` |
| Local Steam dedicated server manifest, app 380870 | Build ID `27379959` |

Steam build IDs identify separate applications. Compare each ID to its own
baseline. Before a reference run, check both current startup versions. Stop and
report a mismatch before deriving protocol behavior from another version.

The [two official joins](RAKNET.md) used isolated profiles on 2026-12-21.
All four fresh logs report 42.23.0 and no Steam. The older client log names
Avrix Loader and is used only for version identification. The synthetic
loopback smoke test is excluded from game protocol evidence.

[Password admission](AUTHENTICATION.md) was verified with the stock client
and isolated account data on this build.

[World setup](WORLD.md) leads into [profile and queue handling](PROFILE.md),
[resource loading](LOADING.md), [terrain](TERRAIN.md) and, for an empty
account, [an editor request](CREATE.md) and [initial save](CHARACTER.md).
The verification notes distinguish the earlier full-registry experiment
from the standalone Rust implementation.

**UNVERIFIED** — Steam mode, second-factor login and world entry. See the
[first connection plan](FIRST_CONNECTION.md) for the next checks.
