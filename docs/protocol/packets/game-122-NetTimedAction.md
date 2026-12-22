# NetTimedAction

[Packet index](README.md#two-player-observations) · Game ID 122 · `86 00 7a` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| L | Client | 1 | 51 | 1 | RO-1 | 2105 | 2105 |
| M | Client | 3 | 51–70 | 3 | RO-1 | 9771 | 11659 |
| M | Server | 5 | 7–15 | 2 | RO-1 | 9772 | 11662 |
| N | Client | 33 | 51–2906 | 17 | RO-1 | 8155 | 40000 |
| N | Server | 49 | 7–15 | 2 | RO-1 | 8159 | 40012 |
| R | Client | 1 | 94 | 1 | RO-1 | 55 | 55 |

Reference: `PacketTypes.PacketType.NetTimedAction` and `NetTimedActionPacket`. Observed sizes are samples, not protocol limits.

## Timed action exchange

`Action` uses a byte action reference, a byte state and a signed i16
ConnectionPlayer. N11126 is a 51-byte request. N11131 is a 15-byte
acceptance. N9228 is a seven-byte completion. Accept (2) appends an
i64 duration, including a minus-one sentinel in the captures. Done (3)
ends immediately. [Cancellation](game-121-GeneralAction.md) uses ID 121.

For a request (1), `NetTimedAction` writes two UTF strings for type
and name and a `PZNetKahluaTableImpl` argument table. The name is empty
in every captured request. Strings have an
i16 byte length. Numeric fields use big endian. Tables use an i32
entry count, typed key and typed value for each entry. All observed
outer keys use tag 1 and a UTF string. The following value tags permit
bounded parsing without executing the action.

| Tag | Payload | Example |
| ---: | --- | --- |
| 1 | UTF string | N15671 |
| 2 | f64 | N28870 |
| 3 | Ordinary Kahlua table | N17065 |
| 5 | Boolean byte | N9656 |
| 6 | Player inventory ContainerID and i32 item ID | N8155 |
| 7 | NetObject type 1, i16 index, i32 X and Y, i8 Z | N15538 |
| 8 | PlayerID, i16 OnlineID and i8 player index | N11126 |
| 10 | PlayerID and i32 body part | N14498 |
| 13 | i32 X and Y, i8 Z | N39079 |
| 27 | Null with no additional fields | N9656 |

Ordinary tables have their own tags. String keys use tag 0. Values
observed here are UTF strings (0), f64 (1), tables (2) and booleans (3).
Ruzoid permits up to eight outer entries and two ordinary table levels
of up to 64 entries each. The largest N requests include fragmented
envelopes completed in N39079, N39861 and N40000. Only reassembled
messages are decoded. These checks do not authorize actions or evaluate Lua.

## Unequipping one inventory item

R55 and the separate local services recording (frames 608, 2575 and
3324) contain 94-byte `ISUnequipAction` requests on reliable ordered
channel 1. The first seven bytes select ID 122, a nonzero action byte,
state 1 and local slot 0. The type is followed by the empty name and
four entries. Their order matters because `NetTimedAction.parse`
uses the argument values in iteration order.

| Key | Tag | Payload | Value offset in the envelope |
| --- | ---: | --- | ---: |
| `character` | 8 | i16 OnlineID of the sender and i8 local index 0 | 43 |
| `item` | 6 | Inventory type 7, i16 local slot 0 and i32 item ID | 54 |
| `maxTimeInit` | 2 | f64 50.0 | 76 |
| `reason` | 27 | Null, no bytes | 94 |

The verified decoder binds the nested player to the authenticated
OnlineID (0 and 4 observed) and accepts exactly these arguments.
The simulation must also resolve the item against the sender's worn
or equipped instances before starting and before committing. Removing
a garment leaves the instance in inventory. A cancellation must match
both the session and action reference.

## Result identity and time

`ConnectionPlayer` translates the requesting local slot to the server's
OnlineID. The client matches results to the player and action reference
in `ActionManager.setStateFromPacket`. N34796 and N34985 both request
slot 0. N34798 and N34988 accept with OnlineID 4 and respective durations
−1 and 200093. Both result phases use the OnlineID and go to the
initiating client on reliable ordered channel 1. The i64 is present
only in Accept. N9660/N9673 and N9914/N9919 show Accept (20) and
Done for weapon equip.

`Action.setTimeData` and `ActionManager` use server milliseconds.
`NetTimedAction.getDuration` uses the action's adjusted duration times
20, preserving −1 as a special case. A client-supplied initial value
does not determine the final duration. Ruzoid can choose a bounded
nonnegative duration in milliseconds as server policy, include it once
in Accept, and use that same interval for the simulation deadline.
On successful completion send Done without a suffix. Use a monotonic
clock for scheduling. The time between captured packets includes tick
and transport delay.

**UNVERIFIED** — the stock response duration for unequipping, an
`ISWearClothing` request, other argument tags and server rejection.
The services and R recordings show client requests without stock
unequip replies. None of M, N, L, R or services contains the wear action.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)
