# Static terrain for Build 42.23.0

This developer-only scan reads the unmodified client and the previously
checked furniture index. Normal Cargo builds and server processes need
only the derived collision bit masks. No map files, renderable tiles,
sprite names, object records or scripts are embedded. The read-only
lookup has no effect on a player or the world, so no event is appropriate.
The movement owner checks current openings, furniture and vehicles and
applies gameplay decisions separately.

## Evidence and bounds

- `CellLoader.LoadCellBinaryChunk`, `IsoCell.PlaceLot` and
  `CellLoader.DoTileObjectCreation` bind the local sprite names, then
  create, replace and attach layers. The [shared order](map-order.md)
  selects the objects surviving a replacement. Trees requiring natural
  ground are tested against the correct base. `IsoWorld.registerFakeJumboTree`
  supplies a non-solid tree. Presence of a tree and blocking solidity
  are separate properties.
- `IsoWorld.LoadTileDefinitions` distinguishes collision edges from
  rendering cuts, unbreakable glass, both wall axes, southeast posts,
  door frames, panes and climbable edges. Each `HoppableW/N` adds
  `collideW/N` on its axis even without an explicit collision property.
  The index reports this through the climbable bit. The moving leaf does not
  produce a permanent wall. `IsoGridSquare.RecalcProperties` merges
  surviving properties. A non-climbable collider prevents a climbable
  flag on the same axis. A non-water floor above water removes the
  water obstruction if no other transparent solid remains.
- `IsoGridSquare.CalculateCollide` checks water on either endpoint,
  solidity at the destination, special cases near windows and climbable
  edges, stairs and edges stored on the north or west side. It also checks
  both intermediate squares for a diagonal. `IsoMovingObject.DoCollide`
  calls `testCollideAdjacent`, which also considers special objects.
  Static terrain supplies inputs to those checks. A door or window flag
  identifies the original placement regardless of current state.
- `TreatAsSolidFloor` includes stair support. `getStairs` prioritizes
  top, middle, bottom and west before north at equal height. The ramp
  definitions in the target client have no references in these base
  map headers. Unrecognized layers and unsupported slopes are unknown.
  A skip run within a declared floor contributes no floor or obstacle.
  The available static data does not establish a default surface at
  elevation zero. Procedural changes and later generated squares remain
  **UNVERIFIED**.
- `canReachTo` and `getWallExcludingList` also test wall cuts,
  excluding southeast posts and matching door walls. Aperture direction
  and a cut on an independent object are retained separately. A closed
  garage sprite supplies its own wall cut, which disappears when the
  same member opens. Only the live door state may block its own axis.
  An adjacent independent wall must remain in the static index. The Java
  ignore list starts empty. External script changes are **UNVERIFIED**.
- `BaseVehicle` checks the current room name for a case-sensitive
  `garagestorage` substring. Only this boolean survives the scan.
  Rectangles use global coordinates across source cell boundaries.
  Conflicting room classifications must not create garage access.
- Every checked furniture origin and destination in `cartons.bin` is
  marked as mutable. The single movable item's original transparent
  solidity is excluded from static terrain. The runtime owner applies
  the actual occupancy. Other furniture remains static.

## Generation

Run after regenerating the [map indices](map-discovery.md). Use a new
destination outside the client installation.

```powershell
rustc --edition 2024 -O tools/discover_map.rs -o target/discover_map.exe
& target/discover_map.exe --collision $media crates/world/data target/terrain.bin
```

The root directory addresses source cells by 256-tile X and Y. Each
present cell carries a signed minimum level and a bounded plane table.
Each plane has 32 row offsets for groups of 32 chunks. Homogeneous
rows have no payload. Variable rows use 32 length codes followed by
independent 8×8 chunks in X-major order. Simple terrain uses compact
masks, sparse changes or a local palette. Mixed data can use 24-bit
literals. A lookup never scans previous chunks or expands a plane.
The generator compares each encoded chunk with the source-derived
flags using the production decoder before publishing any file.

The `RZT2` directory uses little-endian 32-bit file offsets. A global
table interns the first 256 distinct mixed terrain words, in deterministic
scan order. Later words still have a direct 24-bit representation.
Forested ground gets an independent 64-bit occupancy mask per tree type.
For a sparse mask, the scanner stores the rank among subsets with the
same population instead of a list of positions. A dense mask remains
literal. Testing one position takes at most 64 small table comparisons
per mask without allocating memory or decoding another chunk.
No probabilistic reconstruction, sampling or rescaling is involved.

## Results

Two complete scans produced identical 21,337,031-byte files with SHA-256
`2a97d034ce7cbef5c580e161335ccd788c1aebdfbc08cf42c2bb8933d21dc2e4`.
The 4,065 source cells contain 7,249 declared cell floors, Z −17 through
29. Of 475,070,464 positions on those floors, 258,295,391 have at least
one retained terrain flag. The [68 unresolved layers](map-audit.md#map-boundaries)
yield 68 unknown squares. All other empty positions on a declared level
remain known holes. Outside the source cell or elevation range the lookup
returns no value.

| Static flag or edge | Count |
| --- | ---: |
| Floor support | 258,012,694 |
| Solid | 38,193,207 |
| Transparent solid | 9,997,519 |
| Exposed water | 9,531,729 |
| Tree | 42,722,368 |
| Stair step | 19,455 |
| Fixed west / north collider | 624,468 / 612,882 |
| Southeast corner | 67,032 |
| Door west / north | 46,341 / 44,514 |
| Window or frame west / north | 54,932 / 52,743 |
| Climbable west / north | 295,362 / 289,318 |
| Fixed reach cut west / north | 945,623 / 928,879 |
| Movable site | 17,122 |
| Vehicle garage room | 31,777 |

These are overlapping properties. Removing cuts belonging to moving
garage leaves changed 8,262 static edges. Twenty garage sites retain
an independent cut on that axis, including four placed open. The
legacy reach mask has no cardinal veto on any of the 90,855 original
door axes. Of the 302,051 storage and furniture masks, 43,413 blocked
directions involving a door on a diagonal also cross a separate fixed
obstruction. Runtime checks must still use the current door state.
