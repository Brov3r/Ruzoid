//! Build 42 game direction checks and bounded inspection of unsupported client reports.
//!
//! The transport remains ignorant of gameplay. This module never schedules an
//! action and does not interpret a valid wire shape as evidence of authority.

use super::replication::Rate;
use protocol::{
    environment::MapRequest,
    objects::Request,
    reference::{self, Direction},
    social,
    vehicles::{
        motion::{Motion, WheellessMotion},
        seats::{Change, Inside},
    },
};

/// Standalone senders for an entry in the game registry.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Senders {
    /// Local slot or connection sends the request.
    Client,
    /// Only the game server sends this message.
    Server,
    /// Both peers send forms of this ID, potentially with different fields.
    Both,
    /// An embedded strike, an unknown ID or a malformed game header.
    Neither,
}

/// Resolves the full big-endian game ID of `body`, including direct world streaming.
///
/// The client has receive hooks outside the generic dispatcher for 40, 42 and
/// 44. The S entry for 42 reserves the unverified client cancellation direction.
fn senders(body: &[u8]) -> Senders {
    let [0x86, hi, lo, ..] = body else {
        return Senders::Neither;
    };
    match u16::from_be_bytes([*hi, *lo]) {
        153..=158 | 306.. => Senders::Neither,
        1
        | 6
        | 8
        | 11
        | 15
        | 29..=30
        | 32..=33
        | 37
        | 41
        | 46..=47
        | 51
        | 68
        | 77
        | 79
        | 91..=92
        | 98
        | 112..=113
        | 121
        | 134
        | 148
        | 166
        | 173
        | 175
        | 194
        | 208
        | 216
        | 224..=226
        | 230..=234
        | 236..=237
        | 239..=241
        | 247..=249
        | 252
        | 255..=256
        | 258
        | 267
        | 272
        | 274
        | 281..=284
        | 286..=287
        | 293
        | 299
        | 305 => Senders::Client,
        7
        | 9
        | 12
        | 20..=22
        | 28
        | 31
        | 34
        | 39..=40
        | 44..=45
        | 48..=50
        | 53..=55
        | 59
        | 64
        | 66..=67
        | 69..=70
        | 73..=76
        | 80
        | 84..=86
        | 88
        | 93..=94
        | 99
        | 101..=106
        | 108..=111
        | 114..=115
        | 117
        | 125
        | 127..=129
        | 131..=132
        | 135
        | 138
        | 150..=151
        | 160..=162
        | 167..=171
        | 176
        | 181..=182
        | 185
        | 188..=190
        | 192..=193
        | 200..=203
        | 206
        | 212
        | 215
        | 219..=220
        | 228
        | 235
        | 253
        | 268..=271
        | 273
        | 275..=278
        | 288
        | 296
        | 298
        | 302..=304 => Senders::Server,
        _ => Senders::Both,
    }
}

/// Reports whether `body` can be submitted by a client before owner checks.
pub(super) fn client(body: &[u8]) -> bool {
    matches!(senders(body), Senders::Client | Senders::Both)
}

/// Reports whether a service may submit `body` to the server transport.
pub(super) fn server(body: &[u8]) -> bool {
    matches!(senders(body), Senders::Server | Senders::Both)
}

/// Non-authorizing result of inspecting a request outside the implemented owners.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Check {
    /// Stage, direction, role or feature restrictions prevent body inspection.
    Restricted,
    /// No approved player-originated field layout is available.
    Unsupported,
    /// The report failed a field or framing check.
    Invalid,
    /// A complete report was recognized without authorizing any state change.
    Recognized,
    /// A connection-local resource limit prevented inspection.
    Limited,
}

/// Checks an additional confirmed client's `body` using the independent `rate` budget.
///
/// No report or field value is retained. The trace distinguishes an unknown
/// variant from a known report with no authoritative operation available.
pub(super) fn inspect(body: &[u8], rate: &mut Rate) {
    if let [0x86, hi, lo, ..] = body {
        let packet_id = u16::from_be_bytes([*hi, *lo]);
        let result = check(body, rate);
        tracing::trace!(
            packet_id,
            length = body.len(),
            ?result,
            "declined game report"
        );
    }
}

/// Checks a previously unhandled `body` without charging the action queue.
///
/// `rate` is scoped to one admitted connection. Known object claims that
/// need an authoritative item type or privileged role are never deserialized.
fn check(body: &[u8], rate: &mut Rate) -> Check {
    let [0x86, hi, lo, ..] = body else {
        return Check::Invalid;
    };
    let id = u16::from_be_bytes([*hi, *lo]);
    if !client(body)
        || matches!(id, 0..=12 | 27 | 38 | 42..=67 | 97 | 99 | 107 | 109 | 114
        | 149 | 156 | 158..=164 | 166 | 182 | 186..=187 | 199 | 202
        | 220..=241 | 255..=260 | 289..=291 | 299 | 303..=305)
    {
        return Check::Restricted;
    }
    if body.len() > 2400 || !rate.admit(64) {
        return Check::Limited;
    }
    let valid = match id {
        72 if body.len() == 72 => WheellessMotion::decode(body).is_ok(),
        71 | 72 => Motion::decode(body).is_ok(),
        78 => Inside::decode(body).is_ok(),
        81..=83 => Change::decode(body).is_ok(),
        118 => MapRequest::decode(body).is_ok(),
        195 | 287 => Request::decode(body).is_ok(),
        293 => social::Request::decode(body, |_| None).is_ok(),
        _ => match reference::validate(body, Direction::Client) {
            Ok(()) => true,
            Err(reference::Error::Unsupported) => return Check::Unsupported,
            Err(_) => false,
        },
    };
    if valid {
        Check::Recognized
    } else {
        Check::Invalid
    }
}

#[cfg(test)]
#[path = "../../tests/unit/udp/packets.rs"]
mod tests;
