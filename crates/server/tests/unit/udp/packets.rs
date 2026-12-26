//! Independent registry and connection bounds for the game message gate.

use super::*;

/// Compares both sender sets to every documented ID, including direct dispatch.
///
/// # Panics
///
/// Fails on an omitted, duplicated, reordered or misclassified packet.
#[test]
fn sender_matrix() {
    let registry = include_str!("../../../../../docs/protocol/REGISTRY.md");
    let mut next = 0_u16;
    for line in registry.lines().filter(|s| s.starts_with("| ")) {
        let mut columns = line.split('|').skip(1).map(str::trim);
        let Some(id) = columns.next().and_then(|s| s.parse::<u16>().ok()) else {
            continue;
        };
        assert_eq!(id, next);
        let receivers = columns.nth(1).unwrap();
        let [hi, lo] = id.to_be_bytes();
        let body = [0x86, hi, lo];
        assert_eq!(client(&body), receivers.contains('S'), "client {id}");
        assert_eq!(
            server(&body),
            receivers.contains(['C', 'L']) || matches!(id, 40 | 42 | 44),
            "server {id}"
        );
        next += 1;
    }
    assert_eq!(next, 306);
    for id in [306_u16, 512, u16::MAX] {
        let [hi, lo] = id.to_be_bytes();
        assert_eq!(senders(&[0x86, hi, lo]), Senders::Neither);
    }
    for body in [&[][..], &[0x86, 1], &[0, 0, 13]] {
        assert_eq!(senders(body), Senders::Neither);
    }
}

/// Checks complete driving, collision, seat and radio forms against malformed variants.
///
/// # Panics
///
/// Fails if a recognized form is accepted with missing or trailing data.
#[test]
fn additional_reports() {
    let mut rate = Rate::default();
    for sample in [
        include_bytes!("../../../../protocol/tests/fixtures/vehicles/motion-drive.bin").as_slice(),
        include_bytes!("../../../../protocol/tests/fixtures/vehicles/motion-backing.bin"),
        include_bytes!("../../../../protocol/tests/fixtures/vehicles/motion-no-wheels.bin"),
        include_bytes!("../../../../protocol/tests/fixtures/vehicles/link-release.bin"),
        include_bytes!("../../../../protocol/tests/fixtures/vehicles/seat-inside.bin"),
        include_bytes!("../../../../protocol/tests/fixtures/vehicles/seat-enter.bin"),
        include_bytes!("../../../../protocol/tests/fixtures/vehicles/seat-switch.bin"),
        include_bytes!("../../../../protocol/tests/fixtures/vehicles/seat-exit.bin"),
        include_bytes!("../../../../protocol/tests/fixtures/social-listen-tv.bin"),
    ] {
        assert_eq!(check(sample, &mut rate), Check::Recognized);
        assert_eq!(
            check(&sample[..sample.len() - 1], &mut rate),
            Check::Invalid
        );
        let mut extra = sample.to_vec();
        extra.push(0);
        assert_eq!(check(&extra, &mut rate), Check::Invalid);
    }
}

/// Excludes nested, server, restricted and oversized traffic before consuming capacity.
///
/// # Panics
///
/// Fails if two sessions share a budget or if an excluded report spends one.
#[test]
fn isolated_budgets() {
    let mut rate = Rate::default();
    for id in [
        1_u16,
        27,
        45,
        57,
        58,
        69,
        70,
        153,
        158,
        199,
        223,
        236,
        255,
        260,
        293 + 256,
    ] {
        let [hi, lo] = id.to_be_bytes();
        assert_eq!(check(&[0x86, hi, lo], &mut rate), Check::Restricted);
    }
    let mut oversized = [0; 2401];
    oversized[..3].copy_from_slice(&[0x86, 0, 72]);
    assert_eq!(check(&oversized, &mut rate), Check::Limited);
    let sample = include_bytes!("../../../../protocol/tests/fixtures/vehicles/motion-drive.bin");
    for _ in 0..64 {
        assert_eq!(check(sample, &mut rate), Check::Recognized);
    }
    assert_eq!(check(sample, &mut rate), Check::Limited);
    assert_eq!(check(sample, &mut Rate::default()), Check::Recognized);
}
