//! Channel settings and delivery of player and service text.

use super::{Error, checked, envelope};

/// Nonnegative server-assigned channel ID. See [the example](crate::social).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ChatId(
    /// Identifier shared by the members of this channel.
    pub i32,
);

/// Channel type determining display settings and message suffix. See [join].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Global player text.
    General,
    /// Ordinary speech within 30 tiles.
    Say,
    /// Raised speech within 60 tiles.
    Shout,
    /// Radio announcements, carried separately by [super::Wave].
    Radio,
    /// Staff-only messages.
    Admin,
    /// Notices authored by the server.
    Server,
    /// Private conversation between two accounts.
    Whisper,
    /// Messages shared by members of a faction.
    Faction,
}

/// Encodes one channel membership for `id` and `kind` with its standard settings.
///
/// Pass the initiating and destination account names in `participants` for
/// a private chat. Other channels require `None`. See [the example](crate::social).
///
/// # Errors
///
/// Rejects negative IDs, missing or unexpected participants and invalid names.
pub fn join(id: ChatId, kind: Kind, participants: Option<(&str, &str)>) -> Result<Vec<u8>, Error> {
    if id.0 < 0 || (kind == Kind::Whisper) != participants.is_some() {
        return Err(Error::Field);
    }
    // The enabled indices follow the ten switches in ChatSettings, beginning
    // with bold and ending with title. Channels share the same font and alpha.
    let standard: &[u8] = &[0, 3, 4, 5, 7, 8, 9];
    let (code, rgb, flags, range, attraction): (i32, [f32; 3], &[u8], f32, Option<f32>) = match kind
    {
        Kind::General => (0, [1.0, 165.0 / 255.0, 0.0], standard, -1.0, None),
        Kind::Whisper => (
            1,
            [85.0 / 255.0, 26.0 / 255.0, 139.0 / 255.0],
            standard,
            -1.0,
            None,
        ),
        Kind::Say => (2, [1.0; 3], &[0, 1, 2, 3, 5, 6, 7, 8, 9], 30.0, Some(15.0)),
        Kind::Shout => (3, [1.0, 0.2, 0.2], &[0, 6, 7, 8, 9], 60.0, Some(-1.0)),
        Kind::Faction => (
            4,
            [22.0 / 255.0, 113.0 / 255.0, 20.0 / 255.0],
            &[0, 7, 8, 9],
            -1.0,
            None,
        ),
        Kind::Radio => (6, [0.7; 3], &[0, 2, 3, 5, 8, 9], -1.0, None),
        Kind::Admin => (7, [1.0; 3], standard, -1.0, None),
        Kind::Server => (8, [0.0, 128.0 / 255.0, 1.0], &[0, 3, 9], -1.0, None),
    };
    let mut w = envelope(270);
    w.int(code);
    w.0.extend(i16::from(kind == Kind::Admin).to_be_bytes());
    w.int(id.0);
    w.0.extend([1, u8::from(kind != Kind::Faction)]);
    for value in rgb.into_iter().chain([1.0]) {
        w.0.extend(value.to_be_bytes());
    }
    w.utf("Dialogue")?;
    w.0.extend((0..10).map(|i| u8::from(flags.contains(&i))));
    w.0.extend(range.to_be_bytes());
    w.0.push(u8::from(attraction.is_some()));
    if let Some(distance) = attraction {
        w.0.extend(distance.to_be_bytes());
    }
    if let Some((sender, recipient)) = participants {
        w.utf(checked(sender, 256)?)?;
        w.utf(checked(recipient, 256)?)?;
    }
    Ok(w.0)
}

/// Encodes a recipient message on channel `id` of type `kind`.
///
/// Supply a server-verified `author` and the validated `text`. General
/// messages have local origin and server notices have normal priority.
/// See the [module example](crate::social).
///
/// # Errors
///
/// Rejects negative IDs, radio-specific messages, blank or control-bearing
/// strings, authors over 256 bytes and text over 2048 bytes.
pub fn message(id: ChatId, kind: Kind, author: &str, text: &str) -> Result<Vec<u8>, Error> {
    if id.0 < 0 || kind == Kind::Radio {
        return Err(Error::Field);
    }
    let mut w = envelope(273);
    w.int(id.0);
    w.utf(checked(author, 256)?)?;
    w.utf(checked(text, 2048)?)?;
    match kind {
        Kind::General => w.0.push(0),
        Kind::Server => w.0.extend([0, 1]),
        _ => {}
    }
    Ok(w.0)
}
