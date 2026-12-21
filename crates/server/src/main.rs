//! Persistent IPv4 server and offline account commands.
//!
//! Run `cargo run -p server` in the directory containing `server.toml`.
//! See `docs/SERVER.md` for configuration and account maintenance.
mod accounts;
mod bootstrap;
mod logging;
mod profiles;
mod settings;
mod udp;
mod wardrobe;

/// Initializes settings and storage before starting the socket owner.
///
/// # Errors
///
/// Propagates invalid arguments, configuration, logging, storage, account,
/// runtime and network errors. The process exits on startup failure.
///
/// # Panics
///
/// The tracing backend panics if it cannot spawn a requested worker thread.
fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mut config = settings::Settings::load(std::path::Path::new("server.toml"))?;
    // Maintenance can run beside the live server, which exclusively owns rotation.
    if !args.is_empty() {
        config.logging.file = tracing_subscriber::filter::LevelFilter::OFF;
    }
    let _guards = logging::init(&config.logging)?;
    let db = accounts::open(&config.database)?;
    if !args.is_empty() {
        let args = args
            .iter()
            .map(|arg| {
                arg.to_str()
                    .ok_or_else(|| anyhow::anyhow!("invalid command encoding"))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        match args.as_slice() {
            ["account", action @ ("create" | "verify"), name] => accounts::run(&db, action, name)?,
            ["account", "ban", name] => accounts::ban(&db, name, Some(""))?,
            ["account", "ban", name, reason] => accounts::ban(&db, name, Some(reason))?,
            ["account", "unban", name] => accounts::ban(&db, name, None)?,
            _ => anyhow::bail!("usage: server [account create|verify|ban|unban NAME [REASON]]"),
        }
        tracing::info!("account operation completed");
        return Ok(());
    }
    let secret = config.secret()?;
    profiles::initialize(&db)?;
    let world = bootstrap::prepare(&config, &db)?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(udp::run(config, secret, db, world))
}
