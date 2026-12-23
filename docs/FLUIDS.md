# Water and petrol in Build 42.23.0

## What owns the liquid

The following paths come from the Java writers and receivers. The local
[fixtures](../crates/protocol/tests/fixtures/README.md) establish no complete
fluid transfer. In particular, the captured [149](protocol/packets/game-149-SyncItemFields.md)
variants have no fluid block.

* **Carried items.** `InventoryItem.save` delegates component state to
  `saveEntity` when required. `InventoryItem.syncItemFields` can send 149 to
  the owner. `IsoGameCharacter.autoDrink` runs outside the client and sends
  149 after drinking on the server. Both `SyncItemFieldsPacket` and
  [136 ItemStats](protocol/packets/game-136-ItemStats.md) have optional
  `FluidContainer` data. A use count alone cannot describe a mixture.
* **Loose items.** `IsoWorldInventoryObject` takes the fluid component from
  the item on creation and returns it in `removeFromSquare`. Preserve one
  balance across [placement](protocol/packets/game-129-AddItemToMap.md) and
  [pickup](protocol/packets/game-120-ItemTransaction.md). The floor object’s
  [197](protocol/packets/game-197-SyncIsoObject.md) writer sends three offsets
  before the optional component. The base `IsoObject.syncIsoObjectSend`
  writes reserve water there instead. Resolve the object class first.
  `InventoryItem.syncItemFields` also has a nearby 136 path for floor items.
* **Water sources.** `IsoObject.getFluidAmount` and `transferFluidTo` distinguish
  infinite supply, finite reserves, an attached container and external
  plumbing. Piped supply depends on shutoff and tile conditions. A connected
  tap can draw from a separate reservoir and purify a sample. Debit the
  actual reservoir. [200](protocol/packets/game-200-ObjectChange.md) can
  change the external supply flag without describing its contents.
* **Fuel.** `IsoObject.getPipedFuelAmount` consults station settings and power
  when initializing finite stock. `setPipedFuelAmount` stores integer units
  in `fuelAmount` and calls `transmitModData`, which routes through
  [199](protocol/packets/game-199-ObjectModData.md). A vehicle's `GasTank`
  uses `VehiclePart.getContainerContentAmount` and its own `contentAmount`.
  [302](protocol/packets/game-302-SyncEntityResource.md) updates a keyed
  entity resource such as `ResourceFluid`. It grants no transfer authority.

## Implemented component checks

The [component codec](../crates/protocol/src/fluids.rs) supports empty containers
and up to three distinct constituents from Water, TaintedWater and Petrol in
the version-253 subset of 136 and 149. It validates the flag word, lengths,
duplicate identities, finite positive amounts, capacity and optional colour
and rain fields. It subtracts volumes largest first in double precision so
that a tiny additional amount cannot disappear into a full litre. Unsupported
custom names and filters fail closed. These [synthetic examples](../crates/protocol/tests/fluids.rs)
do not count as real packet coverage. No inbound item report assigns a liquid
balance, triggers a gameplay event or acknowledges a transfer.

## Proposed server rules

Keep a single versioned balance per item instance or stable world object
within a world reset. Resolve tile indices against loaded chunks. Cache
active balances, index changed objects by chunk and persist only dirty
endpoints on the SQLite worker. Commit both revisions and affected inventory
records atomically. Never keep a second writable balance in a save blob.

The tick validates session generation, action replay, ownership, range,
power, capacity, weight and filters before one [event](EVENTS.md) decision.
Recheck at completion. Reject nonfinite or nonpositive requests and client
balance replacements. `FluidType` assigns Water 1, Petrol 2 and TaintedWater 4.
`FluidContainer.CanTransfer` limits the combined mixture to eight distinct
fluids. `Transfer` bounds the amount by supply and free capacity and moves
proportional shares. Only a server-defined infinite source may avoid a debit.
Publish changes to the owner and relevant observers after commit.

**UNVERIFIED** — Capture filling, pouring, drinking, dropping and retrieving
a partly full bottle, pumping petrol and refueling a vehicle separately.
Establish [122](protocol/packets/game-122-NetTimedAction.md) action names,
arguments, cancellation and reply order, fluid-bearing item and object
records, pump unit conversion, rounding and the [vehicle update](protocol/packets/game-070-VehicleUpdate.md)
path before enabling those operations.
