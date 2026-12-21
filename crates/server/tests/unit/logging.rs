//! Checks the console and file layouts using a thread-local tracing subscriber.

use super::*;
use std::io::Read;
use std::sync::Mutex;

/// Captures a debug event inside a session span, enabling ANSI output when `color` is true.
///
/// Returns the complete UTF-8 record including its trailing newline.
///
/// # Panics
///
/// Panics if the capture pipe cannot be created or read as UTF-8.
fn sample(color: bool) -> String {
    let (mut reader, writer) = io::pipe().unwrap();
    let subscriber = tracing_subscriber::registry()
        .with(LevelFilter::DEBUG)
        .with(
            tracing_subscriber::fmt::layer()
                .event_format(LogFormat)
                .with_ansi(color)
                .with_writer(Mutex::new(writer)),
        );
    tracing::subscriber::with_default(subscriber, || {
        let _span = tracing::info_span!("session", client_id = 7).entered();
        tracing::debug!(count = 3, "loaded");
    });
    let mut line = String::new();
    reader.read_to_string(&mut line).unwrap();
    line
}

/// Checks the timestamp, emitting thread, span context and event fields in a plain record.
///
/// # Panics
///
/// Fails if capture fails, the test thread is unnamed or the layout contains
/// unexpected text, invalid timestamps or ANSI escapes.
#[test]
fn plain_text_includes_local_time_thread_and_structured_fields() {
    let line = sample(false);
    let (time, rest) = line.split_once(" [ ").unwrap();
    assert_eq!(time.len(), 23);
    chrono::NaiveDateTime::parse_from_str(time, "%Y-%m-%d %H:%M:%S%.3f").unwrap();
    assert_eq!(
        rest,
        format!(
            "{} ] DEBUG > session{{client_id=7}} loaded count=3\n",
            thread::current().name().unwrap()
        )
    );
    assert!(!line.contains('\x1b'));
}

/// Verifies that cyan highlighting ends immediately after the debug level.
///
/// # Panics
///
/// Fails if capture fails or the expected color and reset codes are absent.
#[test]
fn colored_level_resets_before_message() {
    assert!(sample(true).contains(" ] \x1b[36mDEBUG\x1b[0m > "));
}
