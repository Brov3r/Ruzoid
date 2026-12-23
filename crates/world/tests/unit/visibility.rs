//! Directed interest transitions, session lifetime and bounded grid searches.

use super::{Change, Index, SessionId, View};

/// Checks that `actual` contains each distinct directed edge in `expected` exactly once.
///
/// Each triple gives the observer, subject and new visibility in that order.
///
/// # Panics
///
/// Fails on an extra, missing or repeated transition.
fn assert_changes(actual: Vec<Change>, expected: &[(u64, u64, bool)]) {
    assert_eq!(actual.len(), expected.len(), "{actual:?}");
    for &(observer, subject, visible) in expected {
        assert!(actual.contains(&Change {
            observer: SessionId(observer),
            subject: SessionId(subject),
            visible,
        }));
    }
}

/// Width selects an inclusive square in XY independently for each observer.
///
/// # Panics
///
/// Fails on an incorrect width step, a circular cutoff or floor-dependent visibility.
#[test]
fn each_observer_has_its_own_radius() {
    let a = SessionId(1);
    let b = SessionId(2);
    for (width, radius) in (12..=20).zip([64., 64., 72., 72., 80., 80., 88., 88., 96.]) {
        let mut index = Index::default();
        assert_changes(index.upsert(a, [-0.0, 0.0, -32.0], width), &[]);
        assert_changes(
            index.upsert(b, [radius, radius, 31.0], 20),
            &[(1, 2, true), (2, 1, true)],
        );
        assert!(!index.visible(a, a));
        assert_eq!(index.observers(b).collect::<Vec<_>>(), [a]);
        index.upsert(b, [radius + 0.25, radius, 31.0], 20);
        assert!(!index.visible(a, b));
        assert_eq!(index.visible(b, a), width < 20);
        assert_eq!(index.observers(b).count(), 0);
    }
}

/// A point query includes the tile itself and each observer's view boundary.
///
/// # Panics
///
/// Fails on an omitted corner, overflow at either world edge or a rounded position.
#[test]
fn observers_at_tile_boundaries() {
    let mut index = Index::default();
    let observer = SessionId(1);
    index.upsert(observer, [-0.0, 0.0, -32.0], 12);
    assert_eq!(index.observers_at([0, 0]).next(), Some(observer));
    assert_eq!(index.observers_at([64, 64]).next(), Some(observer));
    assert_eq!(index.observers_at([65, 64]).next(), None);
    index.upsert(observer, [32.0, 32.0, 31.0], 20);
    assert_eq!(index.observers_at([128, 128]).next(), Some(observer));
    index.upsert(observer, [32.0, 31.75, 31.0], 20);
    assert_eq!(index.observers_at([128, 128]).next(), None);
    index.upsert(observer, [65535.5, 65535.5, 0.0], 12);
    assert_eq!(index.observers_at([u16::MAX; 2]).next(), Some(observer));
    assert_eq!(index.observers_at([0, 0]).next(), None);
}

/// A delayed floor update still reaches nearby observers after the actor leaves.
///
/// # Panics
///
/// Fails if the query duplicates a session or includes the actor or distant peers.
#[test]
fn observers_at_vacated_tile_in_sparse_world() {
    let mut index = Index::default();
    for id in 0..1024_u16 {
        let x = f32::from(id % 32) * 128.0;
        let y = f32::from(id / 32) * 128.0;
        index.upsert(SessionId(u64::from(id)), [x, y, 0.0], 12);
    }
    let actor = SessionId(1024);
    index.upsert(actor, [64.0, 64.0, 0.0], 12);
    index.remove(actor);
    assert_eq!(index.observers(actor).next(), None);
    let mut ids: Vec<_> = index.observers_at([64, 64]).map(|id| id.0).collect();
    ids.sort_unstable();
    assert_eq!(ids, [0, 1, 32, 33]);
}

/// Changes in width and position affect both directions without duplicate edges.
///
/// # Panics
///
/// Fails if crossing a cell boundary churns stable edges or old neighbors remain visible.
#[test]
fn moving_between_cells_only_reports_changed_edges() {
    let mut index = Index::default();
    let a = SessionId(1);
    let b = SessionId(2);
    let c = SessionId(3);
    index.upsert(a, [127.5, 127.5, 0.0], 12);
    index.upsert(c, [65535.5, 65535.5, 0.0], 12);
    assert_changes(index.upsert(b, [200.0, 200.0, 0.0], 20), &[(2, 1, true)]);
    assert_changes(index.upsert(a, [128.0, 128.0, 0.0], 12), &[]);
    assert_changes(index.upsert(a, [128.0, 128.0, 0.0], 14), &[(1, 2, true)]);
    assert_changes(index.upsert(a, [128.0, 128.0, 1.0], 15), &[]);
    assert_changes(
        index.upsert(a, [65500.0, 65500.0, 0.0], 14),
        &[(1, 2, false), (2, 1, false), (1, 3, true), (3, 1, true)],
    );
    assert_eq!(index.observers(a).collect::<Vec<_>>(), [c]);
    assert_eq!(index.observers(b).count(), 0);
    assert_changes(
        index.upsert(a, [65400.0, 65500.0, 0.0], 14),
        &[(1, 3, false), (3, 1, false)],
    );
}

/// Malformed reports leave old membership intact and cannot create observers.
///
/// # Panics
///
/// Fails if an invalid view becomes visible, displaces a good one or emits a delta.
#[test]
fn invalid_upserts_are_atomic() {
    let mut index = Index::default();
    let a = SessionId(1);
    let b = SessionId(2);
    let c = SessionId(3);
    index.upsert(a, [1000.0, 1000.0, 0.0], 12);
    index.upsert(b, [1000.0, 1000.0, 0.0], 12);
    for (position, width) in [
        ([f32::NAN, 1.0, 0.0], 13),
        ([1.0, f32::INFINITY, 0.0], 13),
        ([65536.0, 0.0, 0.0], 13),
        ([0.0, -1.0, 0.0], 13),
        ([0.0, 0.0, 32.0], 13),
        ([0.0, 0.0, -33.0], 13),
        ([0.0; 3], 11),
        ([0.0; 3], 21),
    ] {
        assert_changes(index.upsert(a, position, width), &[]);
        assert_changes(index.upsert(c, position, width), &[]);
        assert!(index.visible(a, b));
        assert_eq!(index.observers(b).collect::<Vec<_>>(), [a]);
    }
    assert_eq!(index.members.len(), 2);
}

/// Late cleanup of an old session cannot remove the replacement generation.
///
/// # Panics
///
/// Fails on a stale observer, duplicate leave or retained empty cell.
#[test]
fn leave_removes_both_directions_and_releases_cells() {
    let mut index = Index::default();
    let a = SessionId(1);
    let b = SessionId(2);
    let next = SessionId(3);
    index.upsert(a, [127.0, 0.0, 0.0], 12);
    index.upsert(b, [128.0, 0.0, 0.0], 12);
    assert_changes(index.remove(a), &[(1, 2, false), (2, 1, false)]);
    assert_changes(
        index.upsert(next, [127.0, 0.0, 0.0], 12),
        &[(3, 2, true), (2, 3, true)],
    );
    assert_changes(index.remove(a), &[]);
    assert!(!index.visible(a, b));
    assert!(!index.visible(b, a));
    assert_eq!(index.observers(a).count(), 0);
    assert_eq!(index.observers(b).collect::<Vec<_>>(), [next]);
    index.remove(next);
    index.remove(b);
    assert!(index.cells.is_empty());
}

/// A thousand occupied cells do not expand either neighborhood search.
///
/// # Panics
///
/// Fails if a local query visits distant occupants or counts shared cells twice.
#[test]
fn sparse_grid_limits_candidates_during_motion() {
    let mut index = Index::default();
    for id in 0..1024_u16 {
        let x = f32::from(id % 32) * 128.0;
        let y = f32::from(id / 32) * 128.0;
        assert_changes(index.upsert(SessionId(u64::from(id)), [x, y, 0.0], 20), &[]);
    }
    let before = View::new([255.0, 255.0, 0.0], 20);
    let after = View::new([256.0, 256.0, 0.0], 20);
    let distant = View::new([2048.0, 2048.0, 0.0], 20);
    assert_eq!(index.candidates(before, None).count(), 9);
    assert_eq!(index.candidates(before, after).count(), 14);
    assert_eq!(index.candidates(before, distant).count(), 18);
    assert_changes(
        index.upsert(SessionId(1024), [255.0, 255.0, 0.0], 20),
        &[(1024, 66, true), (66, 1024, true)],
    );
    assert_changes(index.upsert(SessionId(1024), [256.0, 256.0, 0.0], 20), &[]);
    assert_eq!(
        index.observers(SessionId(1024)).collect::<Vec<_>>(),
        [SessionId(66)]
    );
}

/// Co-located sessions see every other active generation and depart independently.
///
/// # Panics
///
/// Fails on a truncated crowd, stale membership or a lost transition during cleanup.
#[test]
fn shared_spawn_survives_crowd_and_departure() {
    let mut index = Index::default();
    let spawn = [128.0, 128.0, 0.0];
    for id in 0..=1024_u16 {
        let changes = index.upsert(SessionId(u64::from(id)), spawn, 12);
        assert_eq!(changes.len(), 2 * usize::from(id));
        assert!(changes.iter().all(|change| change.visible));
    }
    let first = SessionId(0);
    assert_eq!(index.observers(first).count(), 1024);
    assert_changes(index.upsert(first, [127.0, 128.0, 0.0], 12), &[]);
    for id in (1..=1024_u16).rev() {
        let changes = index.remove(SessionId(u64::from(id)));
        assert_eq!(changes.len(), 2 * usize::from(id));
        assert!(changes.iter().all(|change| !change.visible));
    }
    assert_eq!(index.observers(first).count(), 0);
    assert_eq!(index.cells.len(), 1);
}
