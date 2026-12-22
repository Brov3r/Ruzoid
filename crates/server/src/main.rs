//! Persistent IPv4 server and offline account commands.
//!
//! Settings, logs and persistent data live beside the running executable.
//! See `docs/SERVER.md` for configuration and account maintenance.
mod accounts;
mod bootstrap;
mod events;
mod logging;
mod profiles;
mod settings;
mod udp;
mod wardrobe;

use anyhow::Context;

/// Initializes settings and storage before starting the socket owner.
///
/// # Errors
///
/// Propagates invalid arguments, configuration, logging, storage, account,
/// runtime and network errors. The process exits on startup failure.
///
/// # Panics
///
/// The tracing backend and Tokio require the operating system to start
/// their worker threads.
fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let executable = std::env::current_exe().context("resolve server executable")?;
    let root = executable
        .parent()
        .context("missing executable directory")?;
    let mut config = settings::Settings::load(&root.join("server.toml"))?;
    // Maintenance can run beside the live server, which exclusively owns rotation.
    if !args.is_empty() {
        config.logging.file = tracing_subscriber::filter::LevelFilter::OFF;
    }
    let _guards = logging::init(&config.logging, root.join("logs"))?;
    let db = accounts::open(&root.join("data").join("players.sqlite3"))?;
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
    let drops = profiles::floor_drops(&db, world.content.reset_id)?;
    for drop in &drops {
        let clothing =
            protocol::character::Clothing::from_record(&drop.record, &world.content.definitions)?;
        anyhow::ensure!(clothing.id() == drop.item, "saved floor identity mismatch");
    }
    // Let socket I/O and the single-owner simulation advance independently.
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(udp::run(config, secret, db, world, drops))
}
