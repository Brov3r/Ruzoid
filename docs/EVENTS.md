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
| Chat, 272 | Tick after membership and sender checks | Text | Suppress 273. The author may already see a local echo. |
| Command, 113 | Tick after primary admission and recognition of a supported read-only command | None | Suppress the private server message (273). Unknown commands receive a generic private refusal before dispatch. |
| Whisper, 274 | Tick after partner and capacity checks | None | Create no membership and send neither 270 nor 275. |
| Medical, 35 or 36 | Tick after distance, generation and invitation checks | None | Neither create nor consume consent. |
| Animation, 87 | Tick after owner and visual-state validation | None | Suppress the visual relay. |
| Appearance, 16 | Tick after matching the primary player's saved human visual | None | Suppress the refresh for observers. No save or equipment change occurs. |
| CreateFaction, 252 | Tick after authentication, owner, character and title checks. Recheck title and uniqueness after edits and reserve until SQLite completes. | Title | A veto or failed write publishes no faction or chat. Only durable success enables founder chat and snapshot replay. |
| RenameCarton, 146 | Tick after checking the current disclosed cardboard box, range, label and revision. | Name | Validate the replacement before changing the in-memory label. Cancellation sends no update. |
| Sound, 177, 183 or 184 | Tick after owner and cue validation, including a nearby same-floor tile for 183 and a matching recent shout for the related 180 report | None | Suppress the sound relay. |
| Equip, 122 | Tick after resolving a root item and staging the requested hand(s), including any worn layer removal | Duration | Preserve both hands and clothing. |
| Release, 122 | Tick after resolving a held item, including a short release before placement | Duration | Retain every reference to that item. |
| Container contents, 134 | Tick after checking membership, rate, same-floor reach and a known object and slot, after any join or approach delay and before a shared load or initial loot generation. Recheck generation and reach before delivery. | None | Suppress the private 125 and leave the generation unsubscribed. Duplicate requests during loading or subscription have no new decision. Newly placed boxes use the same policy for nearby players even when the UI omits 134. An approved request reports Applied after durable initialization and queuing, Rejected on failure or Cancelled on departure. Another authorized viewer may still initialize the same slot. |
| Furniture, 122 | Tick after validating the session, range, idle tile, pristine sprite, empty disclosed box, crate or chest with matching orientation or owned package, placement and replay limits. Recheck range at completion. | Duration in whole milliseconds from 10 through 30,000 | A veto, invalid edit, lost range or write failure preserves both locations and uses the private timed rejection. Client cancellation or departure before submission drops the reservation. Publish Applied only after SQLite commits. |
| Move, 120 | Tick after checking the direct parent, subtree, capacity and any square claim. Each stationary endpoint requires prior disclosure to this generation and a current revision. Both are reserved through settlement. | Duration | Preserve source, destination and subtree together. |
| Unequip, 122 | Tick before accepting a worn garment removal | Duration | Leave clothing and inventory untouched. |
| Wear, 122 | Tick after validating the owned garment, conflicting layers and save bounds | Duration | Preserve worn references and appearance. |
| Drop, 120 | Tick before accepting an owned inventory item for a nearby tile | Duration | Leave inventory and floor untouched. |
| Pickup, 120 | Tick after checking the known instance, range, capacity and competing claims on the square | Duration | Preserve the floor item and inventory. |

Primary-slot reports of worn layers (17, 18) and hands (19) cannot change
equipment. Private corrections replay the committed state without an
additional policy decision or a second action outcome. Pending item
actions suppress these corrections until the authoritative result.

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
outside the policy chain. Movement currently lacks a verified correction for
a veto. Automatic clock broadcasts, cleanup and observations do not expose
cancellation. For a new operation specify its owner, editable fields,
validation, refusal behavior, durable boundary and tests for success, veto,
invalid edits, stale sessions and final notification. See the [registry
audit](protocol/REGISTRY.md) before relying on an unseen response.
