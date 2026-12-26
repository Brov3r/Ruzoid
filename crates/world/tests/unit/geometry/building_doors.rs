//! Exhaustive checks of the static double-door and garage membership index.

use super::*;

/// Checks every door edge against the authoritative full group selection.
///
/// # Panics
///
/// Fails on duplicate hosts, shifted floors, mismatched apertures or an
/// owner that cannot replay the state of a complete garage or pair.
#[test]
fn barrier_addresses() {
    let rows = crate::storage::catalog().unwrap();
    let mut hosts = std::collections::HashSet::new();
    for &[a, b, c, d, z, i, _] in rows.doors.iter().chain(&rows.panels) {
        let host = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let index = i16::from(i);
        assert!(hosts.insert(host));
        let obstacle = door_obstacle(host).unwrap();
        if let Some(leaf) = single_door(host, index) {
            assert_eq!((obstacle.owner, obstacle.index), (host, index));
            assert_eq!(obstacle.initially_open, leaf.edge.initially_open);
            assert_eq!(obstacle.north, host[1] != leaf.edge.opposite[1]);
        } else {
            let panel = door_panel(host, index).unwrap();
            assert_eq!(obstacle.north, panel.north());
            assert_eq!(obstacle.initially_open, panel.initially_open);
            let owner = if panel.garage {
                garage_group(host, index)
                    .and_then(|parts| parts.into_iter().find(|p| p.member == 1))
            } else {
                double_group(host, index).map(|[root, ..]| root)
            };
            if let Some(root) = owner {
                assert_eq!((obstacle.owner, obstacle.index), (root.square, root.index));
            }
        }
    }
    assert!(door_obstacle([729, 12145, 256]).is_none());
    assert!(door_obstacle([i32::MIN, 12145, 0]).is_none());
}

/// Checks every host, landing and swept floor for disjoint reversible movement.
///
/// # Panics
///
/// Fails on an overlapping sweep, a wrong moved ordinal, a missing host
/// or a mismatch with the independently enumerated footprint totals.
#[test]
fn reversible_gate_profiles() {
    let mut used = std::collections::HashSet::new();
    let mut spans = [0; 5];
    assert!(SWEEPS.windows(2).all(|pair| pair[0][..5] < pair[1][..5]));
    for &[a, b, c, d, z, flags] in SWEEPS {
        let root = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let control = double_control(root, 1).unwrap();
        let [first, _, _, last] = control.closed;
        assert_eq!(control.health, 100);
        assert_eq!(first.square, root);
        assert_eq!(control.opened[0], first);
        assert_eq!(control.opened[3], last);
        assert_eq!(control.opened[1].opposite, first.square);
        assert_eq!(control.opened[2].opposite, last.square);
        assert_eq!(control.opened[1].host_room, flags & 4 != 0);
        assert_eq!(control.opened[2].host_room, flags & 8 != 0);
        let mut chunks = std::collections::HashSet::new();
        for panel in control.closed {
            for inward in 0..=1 {
                let square @ [x, y, _] = panel.offset(0, inward);
                assert!(used.insert(square));
                assert!(single_door(square, 1).is_none());
                assert!(crate::storage::lookup(square, 1, 0).is_none());
                if inward == 1 {
                    assert!(panel_at(square).is_none());
                }
                chunks.insert([x / 8, y / 8]);
            }
        }
        spans[chunks.len()] += 1;
        for panel in control.closed.into_iter().chain(control.opened) {
            assert!(!panel.initially_open);
            assert_eq!(panel.index, 1);
            assert_eq!(double_control(panel.square, 1), Some(control));
            assert!(double_control(panel.square, 0).is_none());
            assert!(double_control(panel.square, 2).is_none());
        }
    }
    assert_eq!(spans, [0, 198, 118, 0, 20]);
    assert_eq!(used.len(), 2688);
}

/// Exercises negative lookups and verifies projections on both gate axes.
///
/// # Panics
///
/// Fails when an invalid square, a detached pair or an unused center
/// position can identify a gate.
#[test]
fn reversible_gate_positions() {
    let north = double_control([729, 12145, 0], 1).unwrap();
    assert_eq!(north.opened[1].square, [729, 12146, 0]);
    assert_eq!(north.opened[2].square, [732, 12146, 0]);
    let west = double_control([921, 11438, 0], 1).unwrap();
    assert_eq!(west.opened[1].square, [922, 11438, 0]);
    assert_eq!(west.opened[2].square, [922, 11435, 0]);
    assert!(double_control([922, 11437, 0], 1).is_none());
    assert!(double_control([293, 9847, 0], 1).is_none());
    assert!(double_control([15050, 353, 0], 1).is_none());
    assert!(double_control([i32::MIN, 0, 0], 1).is_none());
    assert!(double_control([0, i32::MAX, 0], 1).is_none());
    assert!(double_control([729, 12145, i32::MAX], 1).is_none());
}

/// Verifies that every indexed leaf can be selected by one exact address.
///
/// # Panics
///
/// Fails on an alias to another ordinal, an accidental single-door control,
/// an inconsistent opening or a change to the independently audited counts.
#[test]
fn panel_identity_and_eligibility() {
    let rows = &crate::storage::catalog().unwrap().panels;
    assert_eq!(rows.len(), 12_918);
    let mut counts = [0usize; 7];
    for &[a, b, c, d, z, i, flags] in rows {
        let square = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let index = i16::from(i);
        let panel = door_panel(square, index).unwrap();
        assert_eq!((panel.square, panel.index), (square, index));
        assert_eq!(panel.opposite[2], square[2]);
        assert_eq!(panel.host_room, flags & 4 != 0);
        assert_eq!(panel.opposite_room, flags & 8 != 0);
        assert_eq!(panel.interior_side, flags & 2 != 0);
        assert_eq!(panel.north(), flags & 1 != 0);
        assert!(door_panel(square, index + 1).is_none());
        assert!(door_panel(square, -1).is_none());
        assert!(map_door(square, index).is_none());
        assert!(crate::storage::lookup(square, index, 0).is_none());
        let garage = garage_group(square, index);
        let double = double_group(square, index);
        if panel.garage {
            counts[0] += 1;
            counts[1] += usize::from(panel.initially_open);
            assert!(double.is_none());
            if let Some(group) = garage {
                counts[2] += 1;
                assert_eq!(group[0], panel);
                assert!((2..=6).contains(&group.len()));
                assert_eq!(group.iter().filter(|p| p.member == 1).count(), 1);
                assert_eq!(group.iter().filter(|p| p.member == 3).count(), 1);
                assert!(group.iter().all(|other| panel.agrees(*other)));
            }
        } else {
            counts[3] += 1;
            counts[4] += usize::from(panel.initially_open);
            assert!(garage.is_none());
            if let Some(group) = double {
                counts[5] += 1;
                assert_eq!(group.map(|p| p.member), [1, 2, 3, 4]);
                assert!(group.contains(&panel));
            }
        }
        counts[6] += usize::from(i == 0);
    }
    assert_eq!(counts, [9629, 1351, 9545, 3289, 68, 2112, 8]);
}

/// Checks variable-width garage traversal and rejection of missing edges.
///
/// # Panics
///
/// Fails if the selected member does not come first, previous and next
/// order is reversed, or detached panels can operate as a garage.
#[test]
fn garage_traversal_and_gaps() {
    let group = garage_group([376, 9819, 0], 1).unwrap();
    assert_eq!(
        group.iter().map(|p| p.member).collect::<Vec<_>>(),
        [3, 2, 2, 1]
    );
    let center = group[2];
    let from_center = garage_group(center.square, center.index).unwrap();
    assert_eq!(from_center, [center, group[3], group[1], group[0]]);
    let open = garage_group([13078, 1631, 0], 1).unwrap();
    assert_eq!(open.len(), 6);
    assert!(open.iter().all(|p| p.initially_open));
    assert_eq!(open[5].square, [13083, 1631, 0]);
    assert!(door_panel([15050, 353, 0], 1).is_some());
    assert!(garage_group([15050, 353, 0], 1).is_none());
}

/// Checks the four required positions and the two moving members.
///
/// # Panics
///
/// Fails if a split, misplaced or incomplete pair is treated as complete.
#[test]
fn double_members_and_footprint() {
    let group = double_group([247, 9847, 0], 1).unwrap();
    assert_eq!(
        group.map(|p| p.square),
        [
            [247, 9847, 0],
            [248, 9847, 0],
            [249, 9847, 0],
            [250, 9847, 0]
        ]
    );
    for p in group {
        assert_eq!(double_group(p.square, p.index), Some(group));
    }
    assert_eq!(footprint(2, true), Some((0, 1)));
    assert_eq!(footprint(3, true), Some((3, 1)));
    assert_eq!(footprint(0, false), None);
    assert_eq!(footprint(5, false), None);
    assert!(double_group([293, 9847, 0], 1).is_none());
    assert!(double_group([6250, 5326, 0], 1).is_none());
}

/// Counts exact single-leaf addresses separately from activation and material.
///
/// # Panics
///
/// Fails on a missing static identity, an expanded legacy grant or a wrong gate profile.
#[test]
fn single_placements_include_blocked_leaves() {
    let mut counts = [0; 4];
    for &[a, b, c, d, z, i, _] in &crate::storage::catalog().unwrap().doors {
        let square = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        let index = i16::from(i);
        let leaf = single_door(square, index).unwrap();
        assert!(single_door(square, index + 1).is_none());
        assert!(door_panel(square, index).is_none());
        let category = match (leaf.health, leaf.climbable) {
            (None, false) => 0,
            (Some(500), false) => 1,
            (Some(100), false) => 2,
            (Some(100), true) => 3,
            _ => panic!("inconsistent material and control"),
        };
        if leaf.health.is_some() && !leaf.climbable {
            assert!(leaf.edge.host_room || leaf.edge.opposite_room || leaf.edge.initially_open);
        }
        counts[category] += 1;
    }
    assert_eq!(counts, [1_859, 74_173, 43, 1_862]);
}
