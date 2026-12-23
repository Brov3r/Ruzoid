//! Private, read-only command replies for authenticated world members.

use super::*;
use protocol::objects;

/// Lists only commands available to the ordinary user role.
static HELP: LazyLock<Result<Body, Error>> =
    LazyLock::new(|| reply("Available commands: /help, /version"));

/// Identifies this binary and its compatibility target without client input.
static VERSION: LazyLock<Result<Body, Error>> = LazyLock::new(|| {
    reply(&format!(
        "Ruzoid {} (Project Zomboid Build {})",
        env!("CARGO_PKG_VERSION"),
        protocol::login::VERSION
    ))
});

/// Gives the same answer for unknown commands, arguments and insufficient access.
static UNAVAILABLE: LazyLock<Result<Body, Error>> =
    LazyLock::new(|| reply("Command unavailable. Type /help for available commands."));

/// Encodes server-owned `text` for the channel established by the welcome exchange.
///
/// # Errors
///
/// Returns a framing error if the fixed author or text exceeds chat limits.
fn reply(text: &str) -> Result<Body, Error> {
    social::message(ChatId(5), Kind::Server, "Server", text).map(Body::from)
}

/// Dispatches a fixed command set without exposing player input to listeners.
impl Hub {
    /// Processes rate-limited ID 113 `body` from the confirmed generation `from`.
    ///
    /// A valid but unavailable command gets a private refusal before dispatch.
    /// Cancellation suppresses the response. Success means a reply was queued
    /// or the policy cancelled the command.
    ///
    /// # Errors
    ///
    /// Rejects stale sessions, malformed envelopes and failed reply encoding or
    /// delivery. No other session receives the response.
    pub(super) fn command(&self, from: SessionId, body: &[u8]) -> Result<(), Error> {
        let actor = self.members.get(&from).ok_or(Error::Index)?;
        let objects::Request::Command(input) = objects::Request::decode(body)? else {
            return Err(Error::Message);
        };
        let send = |response: &LazyLock<Result<Body, Error>>| {
            actor
                .mailbox
                .tx
                .try_send(Notice {
                    body: LazyLock::force(response).clone()?,
                    mode: Mode::Reliable,
                    subject: None,
                })
                .map_err(|error| {
                    tracing::trace!(client_id = from.0, %error, "command reply queue unavailable");
                    Error::Index
                })
        };
        let response = match input {
            "/help" => &HELP,
            "/version" => &VERSION,
            _ => return send(&UNAVAILABLE),
        };
        self.events.run(
            Event {
                session: from,
                action: Action::Command,
            },
            || send(response),
        )
    }
}
