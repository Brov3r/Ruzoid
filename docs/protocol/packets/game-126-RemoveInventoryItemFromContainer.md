# RemoveInventoryItemFromContainer

[Packet index](README.md#two-player-observations) · Game ID 126 · `86 00 7e` · **Server → client**

## Build 42.23.0 evidence

The first three bytes are the game marker and big-endian packet ID.
Lengths below include those bytes and exclude transport headers.
See [capture labels and delivery modes](README.md#two-player-observations).

| Run | Sender | Count | Bytes | Distinct sizes | Delivery | First complete frame | Last complete frame |
| --- | --- | ---: | ---: | ---: | --- | ---: | ---: |
| M | Server | 1 | 12 | 1 | RO-1 | 2337 | 2337 |
| N | Server | 21 | 12–23 | 2 | RO-1 | 7795 | 40012 |
| T | Server | 16 | 12–23 | 3 | RO-1 | 640 | 7914 |
| U | Server | 4 | 12–23 | 2 | RO-1 | 11 | 2090 |

Reference: `PacketTypes.PacketType.RemoveInventoryItemFromContainer` and `RemoveInventoryItemFromContainerPacket`. Observed sizes are samples, not protocol limits.

## One item removal

`RemoveInventoryItemFromContainerPacket` writes a
[ContainerID](game-120-ItemTransaction.md), a signed i16 count and
the i32 item instance IDs. Every observed message is from the server with
count one. N7795 uses a player inventory, taking 12 bytes. N7889 and
N7890 use an object container, taking 23 bytes. This notification carries
no serialized item body. The client must already know the container.

The [stationary transfer fixtures](../../../crates/protocol/tests/container_request.rs)
match N7795 to the depositing player's inventory and N7889 to the kind-4
source in N7850 by square, object and container indices. The removal ID
is the child instance, independent of both indices.
`RemoveInventoryItemFromContainerPacket.processClient` removes the
identified item and marks the resolved container explored. **UNVERIFIED**
— resynchronizing an observer that missed the initial disclosure.

At T640 a player inventory removal precedes placement of the same
instance on the floor. T1145 removes one object-container item before
an [inventory addition](game-125-AddInventoryItemToContainer.md).
`RemoveInventoryItemFromContainerPacket.processClient` removes by ID,
sets the explored flag and refreshes the capacity weight for a vehicle
part if applicable. [Floor pickups](game-120-ItemTransaction.md#floor-to-inventory)
use a square removal in its place.

In the [bag transfers](game-120-ItemTransaction.md#carried-containers)
T3768 removes a single instance from player inventory. T3855 and T3903
each send 16 bytes, with kind 8, i16 player OnlineID, i32 bag item ID,
i16 count one and i32 child instance ID following the envelope. The
destination can be inventory or floor. Neither transfer removes the bag.
T7754 and T7813 use kind 6 with the vehicle and part identifiers from
the [corresponding transaction](game-120-ItemTransaction.md#object-containers).

The registry also enables client requests under `Capability.EditItem`.
No ordinary transfer grants this capability. **UNVERIFIED** — multiple
removals and the privileged client edit exchange.

[Fixture tests](../../../crates/protocol/tests/equipment.rs)

For [owned schoolbags](game-125-AddInventoryItemToContainer.md#owned-schoolbags),
the server resolves a direct child of the specified bag before removing
anything. A removal transfers that child's complete record and descendants.
The bag remains in place. If the item is actually in another container, the
inventory is unchanged. Live nested notifications remain **UNVERIFIED**.

For a transfer between two carried bags the private removal identifies only
the source bag and the direct child. It precedes the destination addition,
as derived from [Transaction.updateItem](game-120-ItemTransaction.md#direct-deposits-and-rejection).
This combination is **UNVERIFIED** in captures.

## Craft input

T4909 and `ISHandcraftAction.performRecipe` show the [item additions](game-125-AddInventoryItemToContainer.md#craft-results)
before the single input removal. The private 12-byte envelope has kind 7,
the actor's i16 OnlineID, i16 count one and the consumed i32 instance ID.
The client removes that instance before processing Done. A cancelled
or rejected [handcraft request](game-122-NetTimedAction.md#one-input-handcraft-requests)
never removes an input. **UNVERIFIED** — live consumption for the
sheet and unpacking recipes.

## Self-treatment

`ISApplyBandage.complete` removes the selected instance with
`sendRemoveItemFromContainer`. After the [rag application](game-122-NetTimedAction.md#applying-a-rag-to-oneself)
commits, Ruzoid targets the owner's kind 7 inventory, count one, and
the rag's original i32 ID. It uses ordered channel 1 before Done.
The client deletes that specific inventory instance. The dressing on
the body stores the type only. No replacement item is issued.

## Paired transfers

In a [pair](game-120-ItemTransaction.md#two-rags-in-one-transaction),
`Transaction.updateItem` issues a separate count-one removal before
each corresponding addition. Kind 7 on deposit is private to the actor.
Kind 4 on withdrawal is visible to the actor and eligible observers.
The client removes only the named instance from its current source.
The solo client saw the complete pair leave each source once. **UNVERIFIED**
— live delivery to another viewer.

## Placing a carried box

For the ordinary [furniture placement](game-122-NetTimedAction.md)
path, `ISMoveableSpriteProps.placeMoveable` removes the carried item
after placing the object. The server sends ID 126 to the actor. The
12-byte envelope has kind 7, i16 OnlineID, i16 count one and the i32
instance ID from the [pickup](game-125-AddInventoryItemToContainer.md#carried-cardboard-boxes).
The client removes that inventory instance. Neither a dictionary index
nor a sprite ID identifies the consumed item. **UNVERIFIED** for this
placement in captures. [Synthetic checks](../../../crates/protocol/tests/cartons.rs)
cover the inventory side only.

## Bags on the ground

For a [direct retrieval](game-120-ItemTransaction.md#bags-on-the-ground),
`Transaction.updateItem` sends a removal to relevant connections.
`RemoveInventoryItemFromContainerPacket.setData` and `write` use the
kind-2 endpoint (square and bag item ID), i16 count 1 and the i32 child
ID. The complete envelope is 23 bytes. `processClient` removes the child
from the resolved container and marks it explored. The reverse route
uses the usual private kind-7 removal. **UNVERIFIED** in captures for
a bag on the ground.

## Trade settlement

After [settlement](game-266-TradingUIUpdateState.md) the server sends one private
inventory update per surrendered instance to the affected owner. The container is
the owner's root inventory identified by online ID. Removals precede additions
on reliable ordered channel 1. Instance IDs survive the transfer. Evidence
comes from `TradingManager.update`. A live exchange is **UNVERIFIED**.

## Vehicle cargo

After a successful [retrieval](game-120-ItemTransaction.md#carnormal-cargo)
the server notifies relevant viewers before the private inventory
addition. The 23-byte envelope has kind 6 at offset 3, i32 X and Y
in vehicle-square tiles, signed byte Z, i16 vehicle and part indices,
i16 count 1 at 17 and i32 item ID at 19. T7754 and T7813 establish
the size and direction. The client resolves the installed part,
removes that direct instance and refreshes explored status and
capacity weight in `RemoveInventoryItemFromContainerPacket.processClient`.
Deposits use private root removal instead. **UNVERIFIED** — an
independent sanitized byte sample of the vehicle removal.
