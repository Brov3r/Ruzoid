# RadioServerData

[Packet index](README.md) · Game ID 294 · `86 01 26` · **Both directions**

Load the radio station directory and the radio silence flag.

After the indoor region request, the client sends the header alone.
The server replies with the same ordinal. Both use reliable unordered delivery.

| Exchange | A | B | Request bytes |
| --- | --- | --- | --- |
| RadioServerData | 365 → 367 | 291 → 293 | `86 01 26` |

`ZomboidRadio.WriteRadioServerDataPacket` sends i32 category count,
then UTF category and i32 station count for each. Each station is an
i32 frequency and UTF name. A final boolean byte reports post-radio
silence. Both 439-byte responses include five categories. The
Emergency category at [346,403) has one station, the Automated
Emergency Broadcast System at 96400 in A and 103200 in B. Its frequency
agrees with [ConnectionDetails](game-043-RequestData.md). Ruzoid advertises only this
station and sends false for radio silence. The client iterates the counts.

The A367 fixture isolates the Emergency category. The initial directory is
separate from [recorded media](game-043-RequestData.md) and [player radio tuning](game-210-SyncEquippedRadioFreq.md).
**UNVERIFIED** — live handling of additional Ruzoid stations.

[Fixture tests](../../../crates/protocol/tests/loading.rs) · [Reference joins](README.md#evidence-and-units)

## Runtime station

The world frequency also selects the [hourly bulletin](game-292-WaveSignal.md#hourly-weather)
and the [listener report](game-293-PlayerListensChannel.md#dynamic-emergency-channel).
