# Server events

The [event manager](../crates/server/src/events.rs) runs trusted Rust functions
inside the server. It takes two ideas from [Paper listeners](https://docs.papermc.io/paper/dev/event-listeners/),
ordered handlers and read-only observation. Ruzoid gives the first veto final
effect. A later listener cannot restore a cancelled action. A separate
[admission decision](https://jd.papermc.io/paper/1.21.8/org/bukkit/event/player/AsyncPlayerPreLoginEvent.html)
keeps the login policy distinct from the announcement of a visible player.

## Dispatch

1. The owner resolves the authenticated generation and validates the incoming
   operation, including authority, shape, rate limits and known targets.
   Invalid input never becomes a policy decision. A rate allowance can be
   consumed even on a veto.
2. The owner passes an immutable `Event` and an `Edit` restricted to that
   action. `before` runs in ascending priority order. Equal priorities preserve
   registration order. Each handler sees edits made by its predecessors.
   `Cancel` stops further handlers and publishes `Cancelled` exactly once.
3. The owner validates the resulting values before any effect. Invalid edits
   produce `Rejected`. The owner never silently substitutes the original value.
   A delayed action also checks the session and destination at its deadline.
   SQLite compares the current inventory with the original snapshot on commit.
4. `observe` receives a read-only outcome in registration order. `Applied`
   means the owner executed the operation. For transient fan-out this does
   not guarantee reception by each observer. A durable action waits for the
   transaction result. `Joined` and `Left` describe visibility changes and
   have no cancellation phase.

## Current decisions

The [catalog](CATALOG.md) check runs before world startup. Inspecting
type metadata and rebuilding a disposable cache are local operations with
no player action, editable parameters, cancellation or client response.
Adding a catalog entry grants no gameplay permission and raises no event.
The startup transaction binds the world dictionary once. Registration,
delivery of the immutable world description and retransmissions have no
editable gameplay fields. An incompatible binding stops startup, before
any client can join. Existing admission and inventory decisions still apply.

| Action and input | Owner and timing | Editable value | Effect of a veto |
| --- | --- | --- | --- |
| Admission, 1 | UDP owner after credential verification and account processing, before sending world data | None | Send the existing generic refusal 102. An automatically registered account can already exist. |
| Profile and editor validation, 4 and 5 | Join owner before returning a stored profile or submitting a new one to SQLite. Validate the catalog budget, grants and starting XP on both paths. | None | Structural checks during admission have no separate veto or gameplay event. An invalid design ends the join before publication. |
| Owner body, health and XP, 167, 169 and 172 | UDP owner after the local introduction receipt and accepted publication. Read the verified profile once, including carry limit. | None | A read-only join snapshot has no decision, award or healing effect. Delivery retries do not reread or mutate the survivor. |
| Window injury, 167 | Part of the tick's authorized window action. Check for empty hands or plain supplies, bind the exact hand references and recheck them before submission. Stage the changed body for the same owner generation and commit it with the pane. No second decision. | None | Cancellation or failure leaves the body and held items unchanged. Only the owner receives the committed damage on ordered channel 10. |
| Chat, 272 | Tick after membership and sender checks | Text | Suppress 273. The author may already see a local echo. |
| Command, 113 | Tick after primary admission and recognition of a supported read-only command | None | Suppress the private server message (273). Unknown commands receive a generic private refusal before dispatch. |
| Whisper, 274 | Tick after partner and capacity checks | None | Create no membership and send neither 270 nor 275. |
| Missing recipient and dialog teardown, 278 and 271 | A failed authenticated lookup has no partner. A departure retires a grant only for its original peer generation. | None | Private status and mandatory cleanup. Neither opens a conversation or triggers a policy decision. |
| Medical, 35 or 36 | Tick after distance, generation and invitation checks | None | Neither create an invitation nor issue one-use consent. |
| Decline medical inspection, 37 | Tick checks a pending, unexpired request from the exact live generation. | None | A veto preserves the pending request. Success removes that invitation once. There is no consent or reply. |
| TradeRequest, TradeAccept, TradeReject and TradeClose, 261–263 and 266 | Tick validates slot, generations, mutual view, same floor, range, invitation or pair and rate. | None | A veto preserves the pending request or pair. Relay one invitation, acceptance, rejection or active close. A pending withdrawal is local. Unavailable inventory service gives two private refusals. |
| TradeOffer and TradeSeal, 264–266 | Tick checks both owners and current offers before changing one side. | None | Relay only accepted changes. Offer edits clear both seals. A veto preserves both offers and seals. |
| Trade validity cleanup, 266 | Tick rechecks an open pair on movement and committed inventory changes. | None | Loss of range, visibility or an eligible item closes both windows once. This is mandatory cleanup after an approved action, with no second decision or inventory write. |
| Trade partner departure, 21 | Tick after closing the remaining participant's active window on disconnect. | None | A private text notice explains the closure. No decision or new settlement. Pending invitations and submitted exchanges are excluded. |
| TradeFinalize, 266 | Tick validates both seals, snapshots, capacity, proximity and generation before reserving inventories. | None | A veto closes both windows once and transfers nothing. Publish once after both inventory updates and the history commit, or reject on failure. Only committed changes produce 125 and 126. Disconnect cleanup is observational. |
| Private survivor updates, 27, 28, 170 and 298 | Tick projects a treatment stat after a committed dressing, craft history after a committed recipe and supported injury modifiers on a two-second cadence. | None | 27, 28 and the 298 dressing fields share the original action decision. Periodic 170 and time checkpoints are observations. No additional event runs on delivery or replay. |
| Shutdown, 108 | The listener releases memberships, waits for the tick and database queues to drain, and checks checkpoint results. | None | An observation for entered sessions only. A failed save suppresses the successful-save message. Retries concern only the transport. |
| Cooperative slots, 8 and 9 | After entry the tick verifies the requested stage and slot against the live primary character and disabled additional slots. | None | A protocol refusal cannot grant a second player, replace an authenticated account or start an admission decision. |
| AuthorVisibility, 38 | Tick validates the reporting account, exact target generation and changed hidden state before saving a preference. | None | A veto preserves the private list. Only the owner sees corrections and replay. Publish the outcome after persistence. |
| MapSymbol, 119 | Tick verifies the active account, public texture, quota, symbol owner and operation before queueing one write. Recheck the generation before submission. | None | Cancellation and failed storage have no success reply. A local prediction may persist. Announce only committed public state, including withdrawal. Initial replay and delivery retries make no decision. |
| ServerMap, 39 | Tick observes admission and changes in the minimum server cell for a negotiated width of 13 or 15 chunks, including vehicle occupants. | None | Readiness notification only. A full delivery queue retries the latest grid without another decision. No gameplay action, authorization or world change. |
| Faction map, 118 | The tick checks the enabled visibility mode, both live owners and committed membership before a periodic projection or detail lookup. | None | A read-only view of existing grants. Requests cannot change membership or visibility. Omit every unauthorized subject and empty result. |
| Entry weather, 188 | Entry samples the same elapsed time and climate as the admitted player. | None | A read-only clock projection for the client. Transmission never advances simulation time. |
| Weather radio, 292–294 | The tick observes a validated report on the current station. It resets the aggregate listener flag every ten game minutes. | None | A report has no gameplay authority. Publishing the hourly climate observation needs no decision, item changes or direct reply. |
| Stationary receiver charge, 295 | Tick reconstructs saved battery readings at admission and advances them on the active game clock. | None | Automatic charge and exhaustion notifications are clock observations. No client edits, gameplay decision or item grants. |
| Object appearances, 205 and 211 | The tick replays reset-specific indoor plants on chunk visibility. Industrial fridge overlays follow authorized primary-container disclosure and committed inventory changes. | None | Observations only. No additional decision, client sprite selection or item creation. A denied disclosure or rejected edit produces no appearance change. |
| PlaceItem, 142 | Tick checks a visible floor instance, location, offsets and rotations before queuing the checked replacement. | None | A veto preserves placement. Publish the outcome and viewer updates after storage. |
| ActivateItem, 143 | Tick checks held item, supported flashlight type, available uses and changed activation. | None | A veto preserves the original item. Only durable changes can publish activation. |
| Held light stats, 136 | Tick verifies primary slot, held root instance, source fields and saved charge outside pending changes. | None | Read-only observation. A real discrepancy returns a private 143. No switch, debit, policy callback or peer update follows from a report. |
| Bleeding floor marks, 94 | Tick samples committed exposed glass wounds on a verified solid floor at most twice per second. | None | Cosmetic projection of approved damage only. No damage callback, inventory mutation or persistent mark. Queued observer effects require a current subject generation. |
| UseCharge | Tick checks a held active light and an eligible ten-minute game interval before spending a charge. | None | A veto preserves the charge and corrects the owner. Publish a successful spend after storage. |
| AlarmClock, 140 and 141 | Tick verifies clock ownership or ground address and reach before storage. | None | Cancellation preserves the clock. Publish the outcome after persistence. |
| Door, 197 | Tick verifies a supported operable object, reach, obstructions and saved state. | None | A veto cannot change the door. Project the committed position to observers after the revision check. |
| WindowToggle, 122 and 197 | Tick after binding the timed reference, player, indexed intact pane, position and saved state or verified first indoor side. | None | Veto sends private Reject. Accept and Done authorize the animation. Only a matching subsequent state report and a successful worker commit publish the new opening. A veto or expiry creates no control. |
| Curtain, 122 and 197 | Tick after validating the exact adjacent curtain index, player, reach, reference and saved state. | None | Veto sends private Reject. The zero-duration action completes only after the worker commit. Nearby members including its owner receive the new position. |
| Door and window projection, 215 and 216 | Tick checks the requested chunk, current view and a matching saved object. | None | Read-only replay. No decision or new lock state on request, retry or delivery. |
| Table lamp projection, 214 and 216 | Tick schedules catalog-bound lamp settings at publication, when a chunk enters view and on a nearby chunk request. Delivery rechecks the generation and distance. | None | A read-only view of the existing map has no gameplay decision. No client report changes a bulb or grants an item. |
| Owner status, 167–169 and 171–172 | Tick projects saved character values to the owning session on elapsed intervals. | None | No new gameplay decision, XP award or injury on delivery. |
| DropHeld, 33 | Tick after verifying the primary slot, one held root instance, hand selection, approved square and available storage. Recheck before writing. | None | A veto or known rollback corrects the hands privately. Committed inventory and floor changes precede removal, placement and hand projection. |
| Status probe, 116 | UDP owner after transport confirmation and before account reservation. | None | A private connection count cannot admit a player or trigger a gameplay decision. |
| Missing global table, 148 and 147 | Tick after entry, rate and tag checks. | None | Private read-only absence response. No script runs and no client table becomes authoritative. |
| Item fields, 149 | Tick checks a supported simple root against the owner's saved inventory outside pending writes. | None | Read-only comparison. Only the owner can receive a correction. No field change, inventory grant or policy action. |
| StepOnGlass, 175 | Tick after a verified on-foot entry onto saved glass. Check footwear, current injuries and absence of vehicle occupancy. At most one attempt per entry. Check the tile again before submission. | None | A veto or rollback applies no injury. The selected foot and square are fixed before policy. Only a committed change publishes damage. |
| Player effects, 171 | Owner snapshot during admission from the restored character. | None | Private status only. No effect application or treatment event. |
| Additional game envelopes | A confirmed connection checks ID, direction, size, budget and layout before declining an unsupported form. | None | Parsing, subscription reports and denials of unauthorized vehicle or map changes cannot produce gameplay decisions, grants or observer traffic. |
| Construction, 122 and 123 | The tick checks the generation, timed reference, precise edge and side, hand tools, free slots, materials, level, competing reservations and on-foot access. The exact before and after records, tool, action family and reference are immutable. | Duration in whole milliseconds from 10 through 30,000 | A veto, bad duration or failed transaction sends the private refusal for the original family. Cancellation or departure before submission keeps materials and geometry. Recheck before writing. Commit inventory and square together before changing collision or sending any map delta, owner results and Applied. Replay on entry is observation only. |
| Unsupported construction and fishing starts, 123 and 124 | Tick checks slot zero, fresh reference, valid complete payload and no conflicting inventory or pane action. | None | Admission refusal before an action exists. Only the requesting client receives state 0. No material cost, catch or map mutation. A repeated reference cannot start a second denial. |
| Medical inspection, 24 | Tick after checking the consent, deadline, subject generation, visibility, range and verified health. A stop only revokes the grant. | None | Disclose no data and keep the grant unspent. Success consumes it once and queues a snapshot for the requester only. |
| Observer perks, 209 | Tick on a bounded report by a confirmed player. Resolve all three levels from the server-owned save. | None | Suppress the observer refresh. No branch changes XP or echoes the reported levels. |
| Bare-hand shove reports, 173 and 152 with nested 153 | Tick after admission, report budget, primary slot, assigned hands, held item and applicable wielder and square checks | None | Read-only diagnostics. There is no gameplay decision, change, broadcast, success or refusal. Neither report authorizes damage or a second sound. |
| ChangeSafety, 23 | Tick after membership, primary slot, rate, current state and timer checks. Owner and observer delivery must use the current generation. | None | Keep the current protection state. No timer, owner reply or observer update starts. Timer expiry and reconnect restoration are observations without another decision. |
| Animation, 87 | Tick after owner and visual-state validation | None | Suppress the visual relay. |
| Timed building window, 122 and 121 | Tick after binding the action reference, active actor, exact side, pane and eligible glass tile. Both directions contend for the same pane. Permanent shopfronts only support the timed strike, never a toggle. Recheck the original side and hands before submission. | None | A veto or invalid target uses the private timed rejection. Cancellation before submission consumes the reference without altering the map. Commit allows one Applied observation, private Done and area update 89. Only a clear landing without glass adds 137. |
| Vehicle relevance and registries, 68–70, 75, 76, 77 and 110 | Tick on confirmed entry, approach, periodic visibility check or a rate-limited query from that generation. Validate all vehicle IDs and flags before the first reply. | None | A private projection of committed state. Saved wrecks have empty passenger reports. A confirmed driver in range may receive a private server-authority correction for an introduced stationary wreck. No collision authority or damage is granted. The sedan sends its current occupants. Each viewer receives the initial towing map once, including an empty map with vehicles present. No gameplay mutation, veto, deletion or repeated action on retransmission. |
| CarSignal, 198 (headlights and horn) | Tick for an introduced driver after checking slot, generation, per-session rate, desired state, reply space and horn power. | None | A veto preserves the electrical state and privately projects its current value. Only a change publishes ID 70 to viewers. Horn release on driver loss is cleanup. Headlights stay on until switched off or the server restarts. |
| CarSignal, 198 (brake) | Tick after checking the exact primary-slot boolean command, rate, current driver generation, visible CarNormal and reply capacity. | None | A changed brake indication sends ID 70 to current viewers. A veto returns the previous state privately to undo local prediction. The last requested value is coalesced until the opposite indication or driver departure. Cleanup clears the lights without a second decision. |
| CarEngine, 198 | Tick after validating the exact no-argument command, primary driver, state, battery and permissions. No timed reference exists. | None | A veto preserves Idle and all charge without any reply. Starting prevents any further keyboard action until Idle. Only the original request produces a decision. |
| CarEngine, 122 | Tick after matching the driver's generation, timed reference, ignition access, battery, engine state and reply capacity. | None | A veto refuses the timed action without starting or debiting charge. Success reports once when the start or stop is accepted. Later clock transitions and control assignment are consequences of that request. |
| Move, 120 vehicle cargo | Tick after checking the passenger or on-foot approach, clear path to the active exterior compartment, current vehicle position and generation, disclosure, container, item custody, weight, size, competing claims and reply space. | Duration 10–30,000 ms | Denial consumes the reference and privately rejects. Recheck access at the deadline. After the atomic character and cargo write, publish only the vehicle change to nearby peers and the full transfer sequence to the owner. Loss, rollback and replay never move an item twice. |
| CarHeater, 198 | Tick after validating the exact settings, primary driver, generation, introduced vehicle, running engine for activation, rate and reply space. | None | A repeated setting does nothing. Denial privately restores the existing selector. A committed setting publishes ID 70 and appears in later full introductions. Shutdown clears power without altering the dial or dispatching a second policy. |
| Door, 197 gates and double doors | Tick checks full health against indexed material, latch policy, placement, actor and exact obstruction area. A complete double door has one stationary reporting end and one shared revision for the whole sweep. | None | A veto, stale actor or failed write cannot publish a transition. A committed update uses the checked material health. A moved middle member cannot establish a second state. |
| Door, 197 garage group | Tick verifies every indexed member, the selected edge, correct opening side, character, session, on-foot status, clearance and shared revision. One decision per transition after the report guard. | None | A veto preserves the whole chain. Recheck before worker submission. Commit once under the first end member, then update all affected replay chunks and publish one observer report. A stale actor, failed revision or partial chain cannot change any section. |
| Door, 197 map activation | Tick for an indexed ordinary door without explicit state. First opening requires a verified room side. An initially open leaf may first close from either side. Later changes require the same registered object, current revision, matching actor and exact adjacent side. | None | A veto preserves state. A duplicate cannot reserve the chunk twice. Only a committed change updates the single anonymous replay entry and current observers. An explicit saved lock always takes precedence. Anonymous catch-up during an unfinished chunk replay is observation only. |
| CarTrunkLock, 122 | Tick after decoding the installed part, rider or unobstructed rear access, reference, closed lid, ownership, pending operation and reply budget. Only seated players can unlock the keyless test car. | None | A veto privately refuses without changing the lock. A successful transition publishes the lock separately from cargo access. A completed reference never drives another change. |
| CarPanel, 122 | Tick after both vehicle references, generation, on-foot status, stopped car, model-specific area, clear panel approach, timed reference and capacity checks. | None | A veto privately rejects the request. A change to the hood or trunk lid sends the two timed receipts and an area door update. A replay cannot toggle the part twice. No inventory or repair authorization. |
| CarDoor, 122 | Tick after both vehicle references, primary slot, active generation, range, clear access to the named outside point when on foot, one of four installed door parts, budget and timed reference checks. | None | Veto uses the private timed refusal. Accepted state changes send an instantaneous confirmation and door state. Unsupported doors get no decision. |
| Vehicle sound, 84–86 | Tick compares each admitted listener with the accepted engine and physics state within a 200-tile horizontal range. | None | Sound registration, changed parameters and removal are per-listener projections. They cannot change the car or dispatch the driver decision again. |
| Passenger loading, 79 and 80 | Tick validates generation, published seat, center bounds and a separate active driver on the same vehicle. | None | A private observation of client streaming progress. No world mutation, policy decision, initiation of physics or change to server readiness. |
| CarSeat, 81–83 | Tick after introduction, slot, range, part, seat ownership, visibility, exterior path for entry and transition checks. | None | Veto corrects an entry or switch privately. Exit cleanup cannot be vetoed. Occupants and authority live only for this generation. |
| CarInside, 78 | Tick after verifying the named occupied seat and generation. | None | One accepted placement per entry. A veto or duplicate cannot relay. |
| CarMotion, 71 and 72 | Tick after rate, timestamp, control grant, current seat, physical bounds and a clear [vehicle path](VEHICLES.md#ground-collision-checks). | None | Veto drops the sample without moving the car or passengers. One applied observation per accepted timestamp. Periodic pose checkpoints are storage observations. |
| Car exit, relevance, checkpoint and disconnect | Tick observes mandatory cleanup and publishes projections after membership changes. | None | Session-scoped positions, occupants and authority are released without a second decision. Exit is always available to the matching seated owner. Check the original and fallback egress paths before projection. A private correction after release is observation only. |
| Occupied passenger corrections, 81–83 | Tick after a rate-limited primary-slot report, model ordinal, visible vehicle and two active saved identities. A switch also requires ownership of the source. | None | A conflict is a failed prerequisite. Return a private exit or inverse switch. No authorized action, seat transfer, broadcast or policy decision. |
| AllowClimb, 87 | Tick checks a successful state entry, identity, primary generation, current square, on-foot status, short-lived duplicate guard, orientation, opening and landing. | None | A veto leaves every edge in force. Applied means permission for a single directed crossing, never a position change. Neither outcome echoes an animation. Walking reports recheck the committed map before use, without another event. Another main state or expiry revokes permission. |
| Walking reports, 13 and 14, correction 223 | Tick checks generation, riding state, movement credit and the path from the previous approved position before publication. | None | Position samples and correction delivery are validation and synchronization. Neither is a policy decision. A blocked step cannot alter saved motion, credit, visibility or running state. Only the owner can receive a bounded reliable correction. |
| Map access, 120, 134, 141, 142 and 146 | Tick checks the current edges before the owning item decision and again before a delayed transfer is submitted. | None | No new decision. Denied access cannot disclose contents or grant a transfer. A blocked pending request follows its original failure path once. |
| Calendar, 7, 106 and 191 | Tick at admission and periodic boundaries. The storage worker checkpoints elapsed active time together with movement. | None | Automatic timekeeping and derived environment snapshots are observations. They run no cancellable decision, including on restore. |
| Window and glass, 89 plus 137 | Tick after matching both reports to one current character, an intact indexed pane and a clear opposite landing. Rate and position are checked before dispatch. Reserve once and recheck position before database submission. | None | Cancellation, departure before submission or failed storage sends neither event. Only a durable paired insert publishes both changes. Replayed reports and chunk reloads make no new decision. Stock client visual rollback is unverified. |
| Appearance, 16 | Tick after matching the primary player's saved human visual | None | Suppress the refresh for observers. No save or equipment change occurs. |
| CreateFaction, 252 | Tick after authentication, owner, character and title checks. Recheck title and uniqueness after edits and reserve until SQLite completes. | Title | A veto or failed write publishes no faction or chat. Only durable success enables founder chat and snapshot replay. |
| FactionInvite, 245 | Tick after checking the founder, both sessions, eligibility and invitation uniqueness. | None | Leave the recipient queue and invitations unchanged. A successful offer lasts only for this session pair. |
| FactionAccept, 246 | Tick after checking both generations, outstanding offer, capacity and unique membership. Reserve the account and group until SQLite completes. | None | No new member, snapshot or channel. A failed write does not consume a live invitation. |
| FactionChangeTag, 249 | Tick after owner, tag, color framing and uniqueness checks. Hold the group and tag through the SQLite result. | None | Retain the previous tag and publish no snapshot. |
| FactionRemoveMember, 247 | Tick after matching a non-owner account and verifying the owner's or departing member's authority. | None | No change on rejection. A commit releases the account, updates the public roster and revokes its channel. |
| FactionChangeOwner, 248 | Tick verifies the owner and an eligible online member of the same group. Losing either generation before submission cancels the proposal. | None | A successful transaction transfers ownership and retains the former owner as a member. No channel change. |
| FactionChangeTitle, 250 | Tick checks ownership and reserves a unique name. Recheck syntax, wire size and uniqueness after edits. | Title | Only the committed old and new names go to subscribers. Stale invitations expire on success. |
| FactionDisband, 251 | Tick verifies ownership and reserves the entire group. | None | No change on failure. After commit remove the roster and revoke the channel. The resulting 271 is private and has no separate decision. |
| FactionStats, 254 | Tick checks the primary slot, current membership and a changed pair of preferences. | None | A veto changes neither session state nor other clients. Forward accepted preferences only to peers tracking the same generation. |
| ChangeTextColor, 213 | Tick validates the authenticated slot and a changed normalized color. Check all three components again after edits. | Speech RGB | A veto or invalid edit leaves the previous color and observer cache intact. An accepted color reaches current observers and future introductions. |
| RenameCarton, 146 | Tick after checking the current disclosed cardboard box, range, label and revision. | Name | Validate the replacement before changing the in-memory label. Cancellation sends no update. |
| Sound, 177, 183 or 184 | Tick after owner and cue validation, including a nearby same-floor tile for 183 and a matching recent shout for the related 180 report | None | Suppress the sound relay. |
| Equip, 122 | Tick after resolving a root item, [tool occupancy](protocol/packets/game-122-NetTimedAction.md#equipping-construction-tools) and staging the requested hand(s), including any worn layer removal | Duration | Preserve both hands and clothing. |
| Craft, 122 | Tick after validating the authenticated root input, recipe, capacity, replay reference and every staged output. The recipe, input and reference stay fixed. | Duration in whole milliseconds from 10 through 30,000 | A veto, invalid edit, mismatched input or known storage failure sends the private timed rejection. Cancellation or departure before submission keeps the input. SQLite rechecks the exact registered ingredient and outputs and commits all IDs together. Only then publish additions, removal, Done and Applied. |
| Apply or remove own bandage, 122 | Tick validates generation, reference and own injury. Applying requires a free root rag. Removing requires a clean dressing and room for one server-issued rag. Patient, part, operation, item and reference are immutable. | Duration in whole milliseconds from 10 through 30,000 | Veto, invalid replacement, running before submission or failed storage sends a private rejection. A matching cancellation or departure before submission changes nothing. After the atomic character update, send private item, body and any experience or panic changes and Done, and report Applied once. |
| Release, 122 | Tick after resolving a held item, including a short release before placement | Duration | Retain every reference to that item. |
| Container contents, 134 | Tick after checking membership, rate, same-floor reach and a known object and slot, after any join or approach delay and before a shared load or initial loot generation. Recheck generation and reach before delivery. | None | Suppress the private 125 and leave the generation unsubscribed. Duplicate requests during loading or subscription have no new decision. Newly placed boxes use the same policy for nearby players even when the UI omits 134. An approved request reports Applied after durable initialization and queuing, Rejected on failure or Cancelled on departure. Another authorized viewer may still initialize the same slot. |
| Furniture, 122 | Tick after validating the session, range, idle tile, pristine sprite, empty disclosed box, crate or chest with matching orientation or owned package, placement and replay limits. Recheck range at completion. | Duration in whole milliseconds from 10 through 30,000 | A veto, invalid edit, lost range or write failure preserves both locations and uses the private timed rejection. Client cancellation or departure before submission drops the reservation. Publish Applied only after SQLite commits. |
| Move, 120 | Tick after checking the direct parent, subtree, capacity, [physical rack restrictions](protocol/packets/game-120-ItemTransaction.md#clothing-rack-deposits) and any square claim. Each stationary endpoint requires prior disclosure to this generation and a current revision. Both are reserved through settlement. | Duration | Preserve source, destination and subtree together. |
| MovePair, 120 | Tick once for both immutable IDs of the same simple type, reference, direction and slot after validating generation, source, capacity, disclosure, rack restrictions and reach. Reserve one square and recheck ownership and the complete slot before commit. | Duration in whole milliseconds from 10 through 30,000 | A veto, stale state or write failure preserves both instances and refuses the transaction. Cancellation before submission clears the reservation. Emit Applied and publish both changes only after the common commit. |
| Unequip, 122 | Tick before accepting a worn garment removal | Duration | Leave clothing and inventory untouched. |
| Wear, 122 | Tick after staging the owned garment, displacing the previous single-slot occupant and conflicting layers, and checking save bounds. One decision for the entire change. | Duration | Preserve both instances, worn references and appearance. Publish the new clothing and layers only after commit. |
| Drop, 120 | Tick before accepting an owned inventory item for a nearby tile | Duration | Leave inventory and floor untouched. |
| Pickup, 120 | Tick after checking the known instance, range, capacity and competing claims on the square | Duration | Preserve the floor item and inventory. |

Primary-slot reports of worn layers (17, 18) and hands (19) cannot change
equipment. Private corrections replay the committed state without an
additional policy decision or a second action outcome. Pending item
actions suppress these corrections until the authoritative result.

The tick treats the authenticated [player hotbar report (199)](protocol/packets/game-199-ObjectModData.md#private-equipment-reconciliation)
as a read-only equipment check. A complete divergent layout can request
one private replay of the committed 17/18 pair. No editable parameters,
decision or new outcome exist because neither inventory nor mod data is
changed. A pending inventory operation, an intermediate slot or an
unchanged discrepancy cannot trigger another replay.

[Door reports (197)](protocol/packets/game-197-SyncIsoObject.md#two-reports-for-one-door)
cannot establish a door's initial lock, obstruction or ownership. The
session discards unsupported forms. Explicit saved controls require a
previously projected state. An ordinary indexed leaf without a saved
lock can instead establish a state using the verified side and placed
sprite rules above. A [garage group](protocol/packets/game-197-SyncIsoObject.md#indexed-garage-groups)
requires a complete ordered list. Unsupported locks, incomplete chains
and obstructed closures have no success path.

A reservation on a window or its directly attached curtain excludes
competing strikes and toggles on that host. A controlled pane must
be closed and intact to accept an impact. Its control revision and
health change in the impact transaction. No second decision runs.
The curtain keeps its own position after the pane is destroyed.
Each pane, room side, glass tile and curtain binds to its exact floor.
Two panes sharing a host retain distinct object ordinals. Reservations
remain exclusive to the host but a committed impact retires only its
own ordinal. Pre-damaged and unreachable panes issue no decisions.
The actor's standing permission never by itself grants a glass landing.
A strike toward movable furniture and a move of that furniture exclude
each other before policy. The landing owner rechecks its exact placement
and revision at submission and inside the impact transaction. Placement
on committed glass cannot claim an empty object slot. Picking up an
existing object there remains possible.
The same decisions apply across stories. Snapshot replays are observations.
First indoor openings also reserve a new projection slot. Only one
such reservation per 8-by-8 chunk is active at a time. If the worker
rejects an already confirmed first opening, the actor must reload
because its original lock is unknown. No observer receives an update.

The contents decision describes disclosure, not the lifetime of a client UI.
There is no verified close notification. A distant viewer receives coalesced
changes on return without another decision. A committed transfer publishes a
single outcome after both owners are saved. Initial container population at
startup is part of world restoration before any session exists.

The author, session, action reference, item, partner and destination are
immutable. No handler receives credentials, raw packets, a socket, a database
handle or a mutable world. Chat replacements are checked for length, controls,
blank content and markup. Timed edits must be whole milliseconds in the range
10 to 30,000 inclusive. The same value determines the acceptance message and
the earliest execution time. Successful reservation and queuing of Accept
produce one read-only `Started` notice. A matching 121 cancels only a pending
122 in that session. A [120 rejection](protocol/packets/game-120-ItemTransaction.md#direct-deposits-and-rejection)
from the actor cancels only the matching pending transaction. Departure cancels either action family before submission.
Once submitted, the worker result determines the final `Applied` or `Rejected`
notice even during departure or shutdown. An explicit veto or cancellation
produces `Cancelled`. An invalid replacement produces `Rejected`.

A policy veto settles the validated reference in its own session and
counter before queuing the refusal. A repeated request for that reference
cannot re-enter policy. A malformed request never consumes either counter.

An unhandled, structurally valid timed request may receive a rate-limited
private refusal after dispatch. No gameplay operation was authorized, so
this path dispatches no decision and never announces an outcome. Active
and settled references cannot receive an extra refusal from this path.

A veto or known failure sends the [timed rejection](protocol/packets/game-122-NetTimedAction.md#server-rejection)
or the source-derived 120 refusal. A lost worker result or failed delivery
after submission closes the session for reload. Each bag operation, including
a direct floor transfer, has one Move decision with immutable parent IDs or
square. Its immutable `unequip` flag identifies a direct deposit that also
releases a worn or held item. A veto or rollback preserves both equipment
and membership. Removing a worn layer during Equip, indexed floor changes and private
inventory messages follow the same decision. ID 19 reports only confirm or
request correction of existing hand state. They cannot authorize changes.
Opening the local inventory UI has no verified server request. No open or
close event is inferred from a move or a contents query.

## Registering a policy

Register functions before the shared registry is handed to the UDP and tick
owners. The [ordering tests](../crates/server/tests/unit/events.rs),
[chat tests](../crates/server/tests/unit/udp/replication/services.rs) and
[timed action tests](../crates/server/tests/unit/udp/replication/items.rs)
exercise the same registration interface used at startup.

```rust
events.before(20, |event, edit| {
    match (event.action, edit) {
        (Action::Chat(_), Edit::Text(text)) => {
            if text.trim() == "/private" {
                return Decision::Cancel;
            }
            **text = text.trim().to_owned();
        }
        (Action::Unequip { .. }, Edit::Duration(delay)) => {
            **delay = std::time::Duration::from_millis(250);
        }
        _ => {}
    }
    Decision::Allow
});
```

The example is an optional policy. It is not installed by default.
Code running in a callback must complete synchronously with bounded work.
Keep network and storage I/O outside callbacks. Registration is startup-only
and callback functions cannot capture state. The registry has no dynamic
loader, script interpreter, plugin ABI or isolation for untrusted code.

## Adding a new action

Dispatch once per logical operation, including when several packet shapes
reach the same operation. Keep decoding, fragments, retries, ACKs and timers
outside the policy chain. Collision corrections are limited to physical validation.
An extension veto of walking is still unsupported. Automatic clock broadcasts, cleanup and observations do not expose
cancellation. For a new operation specify its owner, editable fields,
validation, refusal behavior, durable boundary and tests for success, veto,
invalid edits, stale sessions and final notification. See the [registry
audit](protocol/REGISTRY.md) before relying on an unseen response.
