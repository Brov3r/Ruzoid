//! Persistent IPv4 server and local account and container commands.
//!
//! Settings, logs and persistent data live beside the running executable.
//! See `docs/SERVER.md` for configuration and account maintenance.
mod accounts;
mod bootstrap;
mod catalog;
#[cfg(any(target_os = "linux", test))]
mod desktop;
mod events;
mod logging;
mod map_cache;
mod profiles;
mod registry;
mod settings;
#[cfg(test)]
#[path = "../tests/unit/test_registry.rs"]
mod test_registry;
mod udp;
mod vehicles;
mod wardrobe;

use anyhow::Context;
use std::io::Write;

/// Handles standalone information requests or opens the server's local world.
///
/// Catalog, version, license and Linux desktop commands never initialize player storage.
///
/// # Errors
///
/// Propagates invalid arguments, output, configuration, logging, storage,
/// account, runtime and network errors. The process exits on startup failure.
///
/// # Panics
///
/// The tracing backend and Tokio require the operating system to start
/// their worker threads.
fn main() -> anyhow::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if let [arg] = args.as_slice() {
        match arg.to_str() {
            Some("--license") => {
                std::io::stdout().write_all(include_bytes!("../../../LICENSE"))?;
                return Ok(());
            }
            Some("--version") => {
                writeln!(
                    std::io::stdout(),
                    "{} {} (Build {})\n{} | {}",
                    env!("CARGO_PKG_DESCRIPTION"),
                    env!("CARGO_PKG_VERSION"),
                    protocol::login::VERSION,
                    env!("CARGO_PKG_REPOSITORY"),
                    env!("CARGO_PKG_LICENSE"),
                )?;
                return Ok(());
            }
            #[cfg(target_os = "linux")]
            Some("--desktop") => return desktop::export(&std::env::current_exe()?),
            _ => {}
        }
    }
    let executable = std::env::current_exe().context("resolve server executable")?;
    let root = executable
        .parent()
        .context("missing executable directory")?;
    if let [command, rest @ ..] = args.as_slice()
        && command == "--catalog"
    {
        return catalog::inspect(&catalog::open(root)?, rest);
    }
    let mut config = settings::Settings::load(&root.join("server.toml"))?;
    // Maintenance can run beside the live server, which exclusively owns rotation.
    if !args.is_empty() {
        config.logging.file = tracing_subscriber::filter::LevelFilter::OFF;
    }
    let _guards = logging::init(&config.logging, root.join("logs"))?;
    let database = root.join("data").join("players.sqlite3");
    if !args.is_empty() {
        let db = accounts::open(&database)?;
        let args = args
            .iter()
            .map(|arg| {
                arg.to_str()
                    .ok_or_else(|| anyhow::anyhow!("invalid command encoding"))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        match args.as_slice() {
            ["container", "register", fields @ ..] => {
                profiles::initialize(&db)?;
                let world = bootstrap::restore(&db)?;
                profiles::register_station(&db, world.reset_id, fields)?;
                return Ok(());
            }
            ["account", action @ ("create" | "verify"), name] => accounts::run(&db, action, name)?,
            ["account", "ban", name] => accounts::ban(&db, name, Some(""))?,
            ["account", "ban", name, reason] => accounts::ban(&db, name, Some(reason))?,
            ["account", "unban", name] => accounts::ban(&db, name, None)?,
            _ => anyhow::bail!(
                "usage: Ruzoid [--version | --license | --catalog [KIND [NAME | #ID]] | account create|verify|ban|unban NAME [REASON] | container register X Y Z OBJECT INDEX CAPACITY [Base.Bag_Schoolbag]]"
            ),
        }
        tracing::info!("account operation completed");
        return Ok(());
    }
    let secret = config.secret()?;
    let registry = {
        let catalog = catalog::open(root).context("open embedded game catalog")?;
        let records: u32 = catalog.query_row("SELECT sum(total) FROM counts", [], |r| r.get(0))?;
        let registry = registry::Registry::load(&catalog)?;
        tracing::info!(
            records,
            build = protocol::login::VERSION,
            "game catalog verified"
        );
        registry
    };
    map_cache::prepare(&root.join("data")).context("prepare map indexes")?;
    let db = accounts::open(&database)?;
    let world = bootstrap::prepare(&config, &db, &registry)?;
    drop(registry);
    profiles::initialize(&db)?;
    let drops =
        profiles::restore_inventory(&db, world.content.reset_id, &world.content.definitions)?;
    let slots =
        profiles::stationary_containers(&db, world.content.reset_id, &world.content.definitions)?;
    let layout = profiles::restore_cartons(&db, world.content.reset_id)?;
    // Let socket I/O and the single-owner simulation advance independently.
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?
        .block_on(udp::run(config, secret, db, world, drops, slots, layout))
}
