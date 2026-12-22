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

| Action and input | Owner and timing | Editable value | Effect of a veto |
| --- | --- | --- | --- |
| Admission, 1 | UDP owner after credential verification and account processing, before sending world data | None | Send the existing generic refusal 102. An automatically registered account can already exist. |
| Chat, 272 | Tick after membership and sender checks | Text | Suppress 273. The author may already see a local echo. |
| Whisper, 274 | Tick after partner and capacity checks | None | Create no membership and send neither 270 nor 275. |
| Medical, 35 or 36 | Tick after distance, generation and invitation checks | None | Neither create nor consume consent. |
| Animation, 87 | Tick after owner and visual-state validation | None | Suppress the visual relay. |
| Sound, 177 or 184 | Tick after owner and cue validation | None | Suppress the sound relay. |
| Unequip, 122 | Tick before accepting a worn garment removal | Duration | Leave clothing and inventory untouched. |
| Drop, 120 | Tick before accepting an owned inventory item for a nearby tile | Duration | Leave inventory and floor untouched. |

The author, session, action reference, item, partner and destination are
immutable. No handler receives credentials, raw packets, a socket, a database
handle or a mutable world. Chat replacements are checked for length, controls,
blank content and markup. Timed edits must be whole milliseconds in the range
10 to 30,000 inclusive. The same value determines the acceptance message and
the earliest execution time. A matching 121 or a departure cancels a pending
action before submission. After submission the database result determines
the outcome even when the actor leaves. The stock timed rejection form is
**UNVERIFIED**. A veto emits no success and the client may wait for a timeout.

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
