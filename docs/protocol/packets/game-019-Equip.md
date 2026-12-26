# Equip

[Packet index](README.md#two-player-observations) · Game ID 19 · `86 00 13` · **Both directions**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Client | 36 | 13 | 1 | RO-0 | 1908 | 15434 |
| M | Server | 38 | 7 | 1 | RO-0 | 3178 | 15438 |
| N | Client | 8 | 13 | 1 | RO-0 | 558 | 44277 |
| N | Server | 17 | 7–289 | 3 | RO-0 | 562 | 44282 |

Reference: `PacketTypes.PacketType.Equip` and `EquipPacket`. Observed sizes are samples, not protocol limits.

## Hand state

Client messages contain a signed i16 primary slot and two signed i32
item instance IDs in primary and secondary order. Minus one is empty.
N558 clears both hands. N9681 and N9926 carry a primary ID and an empty
secondary hand. M1908 has an unassigned player field of minus one and
empty hands. It cannot authorize a change to an active player.

The server sends an i16 OnlineID followed by a byte status for each hand.
N562 and N5844 contain two zero statuses. A primary status of one adds
an i32 byte count, a [version-253 item](game-125-AddInventoryItemToContainer.md)
and an extra-visual boolean. That boolean is false in N9671 and N9918,
with 277-byte and 80-byte items respectively. The item bodies match those
introduced in N9649 and N9906. The secondary status is zero.
`EquipPacket` resolves submitted IDs against the sender's inventory.

N9656 and N9910 request `ISEquipWeaponAction` via
[NetTimedAction](game-122-NetTimedAction.md). In both sequences a server
Equip precedes Done, and the 13-byte client Equip follows Done.
`EquipPacket.processClient` reports the local player's resulting hands
back to the server. An echo of already applied hand state is not a
second equip decision. The stock server forwards resolved hand state
to other clients. The local recipient looks up the item by instance ID
and a remote recipient can render the supplied record.

The two observed weapon replies omit the optional visual.
`EquipPacket.write` includes it for an item with a visual, such as a
starter garment. These weapon samples cannot verify a garment-in-hand
reply. No hand update may create a second owned inventory instance.

T630 and T850 contain the seven-byte empty-hands server form following
garment removal and before [Done](game-122-NetTimedAction.md). T632
and T852 contain the corresponding client acknowledgments. No hand
message accompanied the subsequent wear completions at T747 and T946.

## Secondary and shared instances

The [timed equipment changes](game-122-NetTimedAction.md) in T show
three additional combinations. Status 1 has the same layout in either
hand. Status 2 has no suffix and aliases a nonempty primary item. Only
the secondary slot can use it. Both slots must resolve to existing
inventory instances. No additional copy appears in the inventory.

| Server frame | Primary | Secondary | Client report |
| --- | --- | --- | --- |
| T1165 | 1, 224-byte item | 0 | T1167, ID and −1 |
| T1744 | 1, retained item | 1, 102-byte item | T1746, two distinct IDs |
| T1804 | 0 | 1, previous primary | T1805, −1 and ID |
| T2079 | 0 | 1, 94-byte item | T2081, −1 and new ID |
| T2907 | 1, 80-byte item | 2 | T2909, same ID twice |

The `Hands` codec handles these combinations. The primary-only
`Packet` variants reject a nonempty secondary slot to avoid silently
losing it. T4254 and T4406 resend the same shared two-hand state after
removing a garment. A removal must preserve existing hand state.
T4497 changes to a 367-byte book and clears the secondary slot.
Its visual flag is also false.

`IsoGameCharacter.save` records two i32 inventory indices after XP.
`IsoPlayer.save` also records two i16 indices into the saved item
list after the worn table. Each location uses primary then secondary
order. A672 has absent indices in both locations. A read-only check of
the official T server's version-253 character in `networkPlayers`
found index 8 and −1 in both pairs, after the book was equipped.

## Hand visuals and saved state

`EquipPacket.write` sends the same item's `ItemVisual.save` immediately
after the true visual flag. This second copy is outside the preceding
i32 byte count. In a [starter record](game-005-CreatePlayer.md#clothing-and-inventory)
the visual starts after the instance ID and the 0x48 save flags.
The general base item format may also put an i32 use count and one
condition byte before the embedded visual. See
[InventoryItem.save](game-220-AddItemInInventory.md).
The reader checks the second copy against the embedded bytes, including
the texture flags and the six body region arrays. A shared secondary slot
adds only status 2. A local recipient resolves the existing owned item
before loading the visual. A remote recipient uses the supplied item.

[Ruzoid hand state](game-005-CreatePlayer.md#persisted-hand-references)
uses instance IDs until the save is rebuilt. Clothing sync does not carry
these IDs for unworn items. Send the hand state separately when introducing
a survivor with occupied hands to an observer.

The owner receives the complete held record. Ruzoid sends observers
an empty version of each held bag, preserving identity and visual fields
without disclosing its contents. This is a local privacy policy.
The inventory and persisted bag remain unchanged.

**UNVERIFIED** — nonempty indices across a stock client reload, differing
inventory and serialization order, and the extra visual block in live
traffic. [Synthetic checks](../../../crates/protocol/tests/hand_state.rs)
exercise the source-derived visual form separately from capture coverage.

[Fixture tests](../../../crates/protocol/tests/equipment.rs) ·
[Secondary and shared slots](../../../crates/protocol/tests/hands.rs)

## Held construction tools

The complete [tool save](game-125-AddInventoryItemToContainer.md#pristine-construction-tools)
has no item visual, so the existing ID 19 hand record ends in the false
visual marker. A two-handed tool uses the shared reference for the
second slot. Both the owner and observers see the same pristine state.
The server checks [per-tool occupancy](game-122-NetTimedAction.md#equipping-construction-tools)
before publishing, including after a character reload. **UNVERIFIED**
on live traffic for these five specific records.
