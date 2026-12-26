//! Startup configuration. The configuration contains secrets and must never be logged.
use anyhow::{Context, ensure};
use serde::Deserialize;
use std::{
    collections::HashSet,
    fs::File,
    io::{self, Read, Write},
    net::Ipv4Addr,
    path::Path,
};
use tracing_subscriber::filter::LevelFilter;

/// Validated settings shared by the startup code and UDP owner.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Settings {
    /// Local display name. The captured pong has no name field.
    pub(crate) name: String,
    /// Public welcome text consumed by the client's chat on entry.
    pub(crate) motd: String,
    /// Enable map sharing only between committed members of the same faction.
    pub(crate) faction_map: bool,
    /// Concrete IPv4 endpoint, also advertised during connection setup.
    pub(crate) bind: Ipv4Addr,
    /// UDP listener port.
    pub(crate) port: u16,
    /// Old templates included this limit. Accept it only for migration.
    #[serde(rename = "max_connections")]
    pub(crate) legacy_connections: Option<usize>,
    /// Optional per-region and per-profession replacements.
    pub(crate) spawn: Vec<world::SpawnRule>,
    /// Transport password, empty for an open transport.
    password: String,
    /// Separate RCON credentials. No RCON socket is opened.
    rcon: Rcon,
    /// Source addresses refused before allocating session state.
    pub(crate) banned_ips: HashSet<Ipv4Addr>,
    /// Game account policy, applied after RakNet setup.
    pub(crate) auth: Auth,
    /// Independent tracing thresholds.
    pub(crate) logging: Logging,
}

/// Bounds and admission policy for game Login.
#[derive(Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Auth {
    /// Concurrent player reservations, including pending account checks.
    pub(crate) max_players: usize,
    /// Simultaneous transports awaiting authentication, independent of world slots.
    pub(crate) pending_handshakes: usize,
    /// Whether a new name can be registered by its first successful Login.
    pub(crate) auto_register: bool,
    /// Whether names may contain non-ASCII characters.
    pub(crate) allow_non_ascii: bool,
    /// Permanent registrations per IPv4 address. Zero disables the limit.
    pub(crate) max_accounts_per_ip: u32,
    /// Maximum measured round-trip time in milliseconds. Zero disables the check.
    pub(crate) ping_limit_ms: u32,
    /// Maximum Login attempts per source address per one-minute interval.
    pub(crate) attempts_per_minute: u32,
    /// Time in seconds for receiving Login and completing account checks.
    pub(crate) login_timeout_secs: u64,
}

/// Default local no-Steam policy.
impl Default for Auth {
    /// Allows new password accounts with the captured ASCII policy.
    fn default() -> Self {
        Self {
            max_players: 32,
            pending_handshakes: 256,
            auto_register: true,
            allow_non_ascii: false,
            max_accounts_per_ip: 0,
            ping_limit_ms: 0,
            attempts_per_minute: 30,
            login_timeout_secs: 15,
        }
    }
}

/// Reserved administration settings with a separate secret.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Rcon {
    /// RCON secret, never passed to RakNet.
    password: String,
}

/// Independent severity thresholds. Both outputs default to informational events.
#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Logging {
    /// Console floor or off.
    #[serde(deserialize_with = "level")]
    pub(crate) console: LevelFilter,
    /// Rolling file floor or off.
    #[serde(deserialize_with = "level")]
    pub(crate) file: LevelFilter,
}

/// Parses a tracing level from `input` without echoing configuration data.
///
/// # Errors
///
/// Rejects unknown levels and non-string values.
fn level<'de, D: serde::Deserializer<'de>>(input: D) -> Result<LevelFilter, D::Error> {
    String::deserialize(input)?
        .parse()
        .map_err(|_| serde::de::Error::custom("invalid logging level"))
}

/// No packet-level formatting by default.
impl Default for Logging {
    /// Returns lifecycle logging for both destinations.
    fn default() -> Self {
        Self {
            console: LevelFilter::INFO,
            file: LevelFilter::INFO,
        }
    }
}

/// Local development defaults.
impl Default for Settings {
    /// Returns a loopback listener with the default admission and logging policy.
    fn default() -> Self {
        Self {
            name: "Ruzoid".into(),
            motd: String::new(),
            faction_map: false,
            bind: Ipv4Addr::LOCALHOST,
            port: 16261,
            legacy_connections: None,
            spawn: Vec::new(),
            password: String::new(),
            rcon: Rcon::default(),
            banned_ips: HashSet::new(),
            logging: Logging::default(),
            auth: Auth::default(),
        }
    }
}

/// Startup-only I/O and validation.
impl Settings {
    /// Reads `path` and creates a commented configuration on first startup.
    ///
    /// The template is embedded in the binary. Exclusive creation protects files
    /// that appear between the initial open and the creation attempt.
    ///
    /// # Errors
    ///
    /// Fails on creation or write errors, unreadable, empty, oversized or malformed
    /// settings. Errors omit source lines. Existing files are never rewritten.
    pub(crate) fn load(path: &Path) -> anyhow::Result<Self> {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                match File::create_new(path) {
                    Ok(mut created) => {
                        created
                            .write_all(include_bytes!("../../../server.example.toml"))
                            .context("write initial server.toml")?;
                        created.sync_all().context("flush initial server.toml")?;
                    }
                    Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error).context("create server.toml"),
                }
                File::open(path).context("open initial server.toml")?
            }
            Err(e) => return Err(e.into()),
        };
        let mut input = String::new();
        file.take(65537).read_to_string(&mut input)?;
        ensure!(input.len() <= 65536, "server.toml exceeds 64 KiB");
        ensure!(!input.trim().is_empty(), "empty server.toml");
        Self::parse(&input)
    }

    /// Formats the public greeting once per startup stage using the client's chat line marker.
    pub(crate) fn welcome_message(&self) -> String {
        self.motd.replace('\n', " <LINE> ")
    }

    /// Converts `input` to a bounded server configuration.
    ///
    /// # Errors
    ///
    /// Rejects unknown keys, invalid endpoints, unsafe names and out-of-range capacities.
    fn parse(input: &str) -> anyhow::Result<Self> {
        let cfg: Self = toml::from_str(input)
            .map_err(|err| anyhow::anyhow!("invalid server.toml at bytes {:?}", err.span()))?;
        ensure!(
            !cfg.name.trim().is_empty()
                && cfg.name.len() <= 128
                && !cfg.name.chars().any(char::is_control),
            "invalid server name"
        );
        ensure!(
            !cfg.bind.is_unspecified()
                && !cfg.bind.is_multicast()
                && !cfg.bind.is_broadcast()
                && cfg.port != 0,
            "use a concrete IPv4 address and nonzero port"
        );
        ensure!(
            cfg.legacy_connections
                .is_none_or(|old| (1..=128).contains(&old)),
            "remove invalid legacy max_connections and use auth.max_players"
        );
        ensure!(
            cfg.motd.len() <= 4096 && !cfg.motd.chars().any(|c| c.is_control() && c != '\n'),
            "motd must fit 4096 UTF-8 bytes and contain no control characters except newlines"
        );
        ensure!(
            i16::try_from(cfg.welcome_message().len()).is_ok(),
            "motd exceeds the game string limit after line break expansion"
        );
        ensure!(
            cfg.rcon.password.len() <= 1024 && !cfg.rcon.password.contains('\0'),
            "invalid RCON password"
        );
        ensure!(
            !cfg.password.contains('\0') && cfg.password.len() <= 71,
            "server password must fit 71 UTF-8 bytes"
        );
        ensure!(
            (1..=128).contains(&cfg.auth.max_players),
            "auth.max_players must be 1 through 128"
        );
        ensure!(
            (1..=1024).contains(&cfg.auth.pending_handshakes),
            "auth.pending_handshakes must be 1 through 1024"
        );
        ensure!(
            (1..=600).contains(&cfg.auth.login_timeout_secs),
            "auth.login_timeout_secs must be 1 through 600"
        );
        ensure!(
            (1..=6000).contains(&cfg.auth.attempts_per_minute),
            "auth.attempts_per_minute must be 1 through 6000"
        );
        Ok(cfg)
    }

    /// Returns the transport secret derived once from the configured password.
    ///
    /// # Errors
    ///
    /// Propagates password derivation errors.
    pub(crate) fn secret(&self) -> anyhow::Result<Vec<u8>> {
        transport_secret(&self.password)
    }
}

/// Converts `password` to the Build 42 transport representation before starting Tokio.
///
/// # Errors
///
/// Rejects inputs above the non-truncating bcrypt limit or hashing failures.
pub(crate) fn transport_secret(password: &str) -> anyhow::Result<Vec<u8>> {
    if password.is_empty() {
        return Ok(Vec::new());
    }
    let salt = [
        64, 16, 199, 38, 161, 71, 70, 216, 71, 112, 244, 66, 8, 74, 24, 175,
    ];
    Ok(bcrypt::non_truncating_hash_with_salt(password, 12, salt)
        .context("derive transport secret")?
        .format_for_version(bcrypt::Version::TwoA)
        .into_bytes())
}

#[cfg(test)]
#[path = "../tests/unit/settings.rs"]
mod tests;
