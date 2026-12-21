//! Console and rolling file output for the server's tracing events.
//!
//! Both outputs include local time to the millisecond, the emitting thread, the
//! severity, the active span path and the event fields. Only the terminal uses color.

mod files;

use std::io::{self, IsTerminal};
use std::path::PathBuf;
use std::{env, fmt, thread};

use anyhow::Context;
use chrono::Local;
use tracing::{Event, Level, Subscriber};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::filter::{FilterExt, LevelFilter, filter_fn};
use tracing_subscriber::fmt::format::{FormatEvent, FormatFields, Writer};
use tracing_subscriber::fmt::{FmtContext, FormattedFields};
use tracing_subscriber::prelude::*;
use tracing_subscriber::registry::LookupSpan;

/// Resolves the log directory without creating it.
///
/// Returns the workspace's `logs/` directory for a debug-assertion build under
/// the workspace's `target/` directory. Other binaries use `logs/` beside the executable.
///
/// # Errors
///
/// Returns an error if the executable path, its parent or the required workspace
/// ancestor cannot be determined.
fn log_dir() -> io::Result<PathBuf> {
    let exe = env::current_exe()?;
    let dir = exe
        .parent()
        .ok_or_else(|| io::Error::other("missing executable directory"))?;
    if cfg!(debug_assertions) {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .ancestors()
            .nth(2)
            .ok_or_else(|| io::Error::other("missing workspace root"))?;
        if dir.starts_with(root.join("target")) {
            return Ok(root.join("logs"));
        }
    }
    Ok(dir.join("logs"))
}

/// Installs a subscriber with independent console and file thresholds from `levels`.
///
/// Keep the returned worker guards alive through shutdown. Disabled destinations
/// allocate no worker and open no file. The global filter skips disabled callsites.
///
/// # Errors
///
/// Propagates enabled file initialization and global subscriber registration errors.
///
/// # Panics
///
/// The logging backend panics if it cannot spawn a requested worker thread.
pub(crate) fn init(levels: &crate::settings::Logging) -> anyhow::Result<Vec<WorkerGuard>> {
    let mut guards = Vec::new();
    let file = if levels.file == LevelFilter::OFF {
        None
    } else {
        let dir = log_dir().context("locate log directory")?;
        let (writer, guard) =
            tracing_appender::non_blocking(files::LogFile::open(dir).context("open file log")?);
        guards.push(guard);
        Some(
            tracing_subscriber::fmt::layer()
                .event_format(LogFormat)
                .with_ansi(false)
                .with_writer(writer)
                .with_filter(levels.file.and(filter_fn(|metadata| {
                    metadata.target() != "ruzoid::file_error"
                }))),
        )
    };
    let console = if levels.console == LevelFilter::OFF {
        None
    } else {
        let (writer, guard) = tracing_appender::non_blocking(io::stdout());
        guards.push(guard);
        let color =
            io::stdout().is_terminal() && env::var_os("NO_COLOR").is_none_or(|v| v.is_empty());
        Some(
            tracing_subscriber::fmt::layer()
                .event_format(LogFormat)
                .with_ansi(color)
                .with_writer(writer)
                .with_filter(levels.console),
        )
    };
    tracing_subscriber::registry()
        .with(levels.console.max(levels.file))
        .with(file)
        .with(console)
        .try_init()
        .context("install global tracing subscriber")?;
    Ok(guards)
}

/// Shared layout for plain file records and terminal records with optional ANSI colors.
struct LogFormat;

/// Formats events with span context from subscriber `S` and field formatter `N`.
///
/// The subscriber must support lookups for any borrow duration. The formatter
/// must work with any writer lifetime and have no non-static borrows.
impl<S, N> FormatEvent<S, N> for LogFormat
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    /// Writes a newline-terminated record for `event` to `writer`.
    ///
    /// Uses `ctx` to visit spans from root to leaf. An unnamed thread is identified
    /// by its runtime ID. Returns `Ok(())` once the formatted record has been written.
    ///
    /// # Errors
    ///
    /// Returns [`fmt::Error`] if a field formatter or the destination fails.
    /// The destination may contain a partial record.
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        let now = Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
        let thread = thread::current();
        write!(writer, "{now} [ ")?;
        match thread.name() {
            Some(name) => write!(writer, "{name}")?,
            None => write!(writer, "{:?}", thread.id())?,
        }
        write!(writer, " ] ")?;
        let level = *event.metadata().level();
        if writer.has_ansi_escapes() {
            let color = match level {
                Level::ERROR => 31,
                Level::WARN => 33,
                Level::INFO => 32,
                Level::DEBUG => 36,
                Level::TRACE => 90,
            };
            write!(writer, "\x1b[{color}m{level}\x1b[0m")?;
        } else {
            write!(writer, "{level}")?;
        }
        write!(writer, " > ")?;
        if let Some(scope) = ctx.event_scope() {
            for span in scope.from_root() {
                write!(writer, "{}", span.name())?;
                let ext = span.extensions();
                if let Some(fields) = ext.get::<FormattedFields<N>>()
                    && !fields.is_empty()
                {
                    write!(writer, "{{{fields}}}")?;
                }
                write!(writer, " ")?;
            }
        }
        ctx.field_format().format_fields(writer.by_ref(), event)?;
        writeln!(writer)
    }
}

#[cfg(test)]
#[path = "../tests/unit/logging.rs"]
mod tests;
