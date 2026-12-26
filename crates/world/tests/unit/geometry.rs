//! Static reach at indexed locations and at the boundaries of the world.

use super::*;

/// Checks that an opening at `host` and `object` owns no storage slots.
///
/// # Panics
///
/// Fails if a primary or secondary compartment shadows an opening.
fn separate_object(host: [i32; 3], object: i16) {
    for index in [0, 1] {
        assert!(storage::lookup(host, object, index).is_none());
    }
}

/// Checks shared object ordinals, glass destinations and fixed wall reach.
///
/// # Panics
///
/// Fails if a new slot steals an opening, suppresses broken glass or grants
/// access through a separate solid wall next to a trim or damage variant.
#[test]
fn storage_shares_squares_without_aliasing_openings() {
    let map = storage::catalog().unwrap();
    for &[a, b, c, d, z, object, _] in map.doors.iter().chain(&map.panels) {
        let host = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            i32::from(i8::from_be_bytes([z])),
        ];
        separate_object(host, i16::from(object));
    }
    assert!(map_door([10793, 10034, 0], 4).is_some());
    assert!(door_panel([10730, 9753, 0], 2).is_some());
    assert!(window_placement([10604, 9961, 1], 1).is_some());
    assert_eq!(window_glass([10889, 9648, 0], 2), Some([10888, 9648, 0]));
    assert!(pane([10653, 10041, 0], 2).is_some());
    for (host, object) in [
        ([10793, 10034, 0], 5),
        ([10730, 9753, 0], 3),
        ([10604, 9961, 1], 2),
        ([10888, 9648, 0], 1),
        ([10653, 10041, 0], 4),
    ] {
        assert!(!storage::lookup_with_policy(host, object, 0).unwrap().1);
    }
    assert!(!reachable([872.5, 9878.5, 0.0], [871, 9878, 0]));
}

/// Checks every indexed appearance against the independent furniture and storage data.
///
/// # Panics
///
/// Fails on an ambiguous address, unsupported slot or wrong fridge threshold.
#[test]
fn visual_sites_match_storage() {
    assert_eq!(include_bytes!("../../data/visuals.bin").len(), 3534);
    assert!(VISUALS.windows(2).all(|pair| pair[0][..5] < pair[1][..5]));
    let mut families = [0; 4];
    for &[a, b, c, d, index, kind] in VISUALS {
        let x = i32::from(u16::from_be_bytes([a, b]));
        let y = i32::from(u16::from_be_bytes([c, d]));
        let square = [x, y, 0];
        let object = i16::from(index);
        families[usize::from(kind)] += 1;
        assert_eq!(fridge_overlay([x, y, 1], object, 1), None);
        assert_eq!(fridge_overlay(square, object + 1, 1), None);
        if kind == 1 {
            assert_eq!(object, 1);
            assert!(!storage::occupied(square));
            assert!(!crate::furniture::allowed(crate::furniture::Address {
                square,
                object
            }));
            assert_eq!(fridge_overlay(square, object, 1), None);
            continue;
        }
        for slot in [0, 1] {
            assert_eq!(
                storage::lookup(square, object, slot).unwrap().profile,
                crate::loot::Profile::Fridge
            );
        }
        let (few, many) = if kind == 2 {
            ("food_01_62", "food_01_54")
        } else {
            ("food_01_63", "food_01_55")
        };
        assert_eq!(fridge_overlay(square, object, 0), Some(""));
        assert_eq!(fridge_overlay(square, object, 1), Some(few));
        assert_eq!(fridge_overlay(square, object, 6), Some(few));
        assert_eq!(fridge_overlay(square, object, 7), Some(many));
    }
    assert_eq!(families, [0, 518, 28, 43]);
}

/// Verifies sorted, unambiguous addresses against known doors and unsupported sections.
///
/// # Panics
///
/// Fails on a conflicting index, wrong floor, aliased coordinate or known garage section.
#[test]
fn ordinary_doors_bind_exact_instances() {
    assert_eq!(include_bytes!("../../data/doors.bin").len(), 24_410 * 4);
    assert!(DOORS.windows(2).all(|pair| pair[0] < pair[1]));
    let mut framed = 0;
    let mut edges = [0; 3];
    for &[a, b, c, d] in DOORS {
        let host = [
            i32::from(u16::from_be_bytes([a & 127, b])),
            i32::from(u16::from_be_bytes([c, d])),
            0,
        ];
        let index = 2 + i16::from(a >> 7);
        assert!(ordinary_door(host, index));
        assert!(!ordinary_door(host, 5 - index));
        assert_eq!(door_neighbor(host, 5 - index), None);
        match door_neighbor(host, index) {
            None => edges[0] += 1,
            Some([x, y, 0]) if [x + 1, y, 0] == host => edges[1] += 1,
            Some([x, y, 0]) if [x, y + 1, 0] == host => edges[2] += 1,
            _ => panic!("invalid ordinary door edge"),
        }
        assert!(pane(host, 2).is_none() && pane(host, 3).is_none());
        separate_object(host, index);
        assert!(!crate::furniture::allowed(crate::furniture::Address {
            square: host,
            object: 1
        }));
        framed += usize::from(index == 3);
    }
    assert_eq!(framed, 10_275);
    assert_eq!(edges, [202, 12_438, 11_770]);
    assert_eq!(door_neighbor([10768, 10267, 0], 3), Some([10768, 10266, 0]));
    assert_eq!(door_neighbor([10769, 10277, 0], 3), Some([10769, 10276, 0]));
    assert!(ordinary_door([10768, 10267, 0], 3));
    assert!(ordinary_door([10769, 10277, 0], 3));
    for invalid in [
        [10768, 10267, 1],
        [10768 + 32768, 10267, 0],
        [-1, 0, 0],
        [1, 65536, 0],
    ] {
        assert!(!ordinary_door(invalid, 3));
    }
    for y in 10260..=10263 {
        for index in 1..=3 {
            assert!(!ordinary_door([10769, y, 0], index));
        }
    }
}

/// Checks control flags against both ordered address lists and the household observation.
///
/// # Panics
///
/// Fails on a wrong host, unverified aperture or ambiguous attachment.
#[test]
fn opening_bindings_preserve_pane_and_curtain_indices() {
    let mut counts = [0; 3];
    for &[a, b, c, d, flags] in WINDOWS.iter().chain(SIDES) {
        let host = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            0,
        ];
        let index = 2 + i16::from(flags >> 4);
        assert!(opening(host, 5 - index).is_none());
        match opening(host, index) {
            None => counts[0] += 1,
            Some((_, None)) => counts[1] += 1,
            Some((_, Some(curtain))) => {
                assert_eq!(curtain, index + 1);
                counts[2] += 1;
            }
        }
    }
    assert_eq!(counts, [15778, 7505, 4611]);
    let (pane, curtain) = opening([10720, 10630, 0], 3).unwrap();
    assert_eq!(pane.opposite, [10719, 10630, 0]);
    assert_eq!(curtain, Some(4));
    assert!(opening([10720, 10630, 1], 3).is_none());
    assert!(opening([11218, 6774, 0], 2).is_none());
}

/// Checks room membership independently of later objects and obstructions.
///
/// # Panics
///
/// Fails if a room, object index, floor or obstruction permits the wrong approach.
#[test]
fn indoor_opening_requires_a_clear_room_side() {
    let host = [10774, 10270, 0];
    assert!(opening(host, 2).is_none());
    let inside = indoor_opening(host, 2).unwrap();
    assert_eq!(inside.opposite, [10773, 10270, 0]);
    assert!(inside.opposite_clear && !inside.host_clear);
    assert!(indoor_opening(host, 3).is_none());
    assert!(indoor_opening([10774, 10270, 1], 2).is_none());
    assert!(indoor_opening([10772, 10267, 0], 2).is_none());
    let bare = indoor_opening([10767, 10277, 0], 2).unwrap();
    assert!(bare.opposite_clear && !bare.host_clear);
}

/// Matches the two stack shapes observed during the second solo road session.
///
/// # Panics
///
/// Fails if a permanent shopfront can open, a mounted object becomes
/// the pane or the western neighbor is not the landing.
#[test]
fn facade_panes_match_observed_object_indices() {
    let shop = [11687, 8375, 0];
    let room = [11685, 8389, 0];
    assert_eq!(pane(shop, 1).unwrap().opposite, [11686, 8375, 0]);
    assert!(opening(shop, 1).is_none());
    assert!(indoor_opening(shop, 1).is_none());
    assert!(pane(shop, 2).is_none());
    assert!(pane(room, 2).is_none());
    assert!(pane(room, 4).is_none());
    assert_eq!(pane(room, 3).unwrap().opposite, [11684, 8389, 0]);
    let inside = indoor_opening(room, 3).unwrap();
    assert!(inside.host_clear && !inside.opposite_clear);
    assert_eq!(opening(room, 3).unwrap().1, Some(4));
}

/// Checks every supplemental address against both established glass indices.
///
/// # Panics
///
/// Fails on a shared endpoint, an ambiguous slot, a stale byte count or
/// an opening state registered for a permanent shopfront.
#[test]
fn facade_endpoints_are_disjoint_and_shopfronts_never_open() {
    let mut endpoints = std::collections::HashSet::new();
    let mut counts = [0; 2];
    assert_eq!(
        FACADES.len() * 5,
        include_bytes!("../../data/facade-panes.bin").len()
    );
    for &[a, b, c, d, flags] in WINDOWS.iter().chain(SIDES) {
        let host = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            0,
        ];
        let address = pane(host, 2 + i16::from(flags >> 4)).unwrap();
        endpoints.insert(host);
        endpoints.insert(address.opposite);
    }
    for &[a, b, c, d, flags] in FACADES {
        let host = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            0,
        ];
        let ordinary = flags & 4 != 0;
        let index = if ordinary { 3 } else { 1 };
        let address = pane(host, index).unwrap();
        assert!(address.host_clear && address.opposite_clear);
        assert!(endpoints.insert(host));
        assert!(endpoints.insert(address.opposite));
        assert_eq!(opening(host, index).is_some(), ordinary);
        assert_eq!(indoor_opening(host, index).is_some(), flags >> 4 != 0);
        assert!(pane(host, 2).is_none());
        counts[usize::from(ordinary)] += 1;
    }
    assert_eq!(counts, [144, 166]);
}

/// Checks signed floor lookup, disjoint ground keys and reachable interior sides.
///
/// # Panics
///
/// Fails on an overlapping index, incorrect sign, blocked interior or
/// aperture permission granted to an inoperable pane.
#[test]
fn multilevel_windows_preserve_legacy_ground_keys() {
    let bytes = include_bytes!("../../data/window-floors.bin");
    let mut previous = None;
    let mut legacy = std::collections::HashSet::new();
    for &[a, b, c, d, _] in WINDOWS.iter().chain(SIDES).chain(FACADES) {
        legacy.insert([a, b, c, d, 0]);
    }
    let mut counts = [0usize; 3];
    let mut indoor = 0;
    let mut active = 0;
    let mut secondary = 0;
    let mut states = [0; 7];
    let (rows, tail) = bytes.as_chunks::<8>();
    assert!(tail.is_empty());
    for (n, &[a, b, c, d, floor, index, flags, metadata]) in rows.iter().enumerate() {
        let key = [a, b, c, d, floor, index];
        assert!(previous.is_none_or(|p| p < key) && !legacy.contains(&[a, b, c, d, floor]));
        previous = Some(key);
        let z = i32::from(i8::from_be_bytes([floor]));
        let host = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            z,
        ];
        separate_object(host, i16::from(index));
        let site = window_placement(host, i16::from(index)).unwrap();
        assert_eq!(site.landing.opposite[2], z);
        assert_eq!(site.secondary, n > 0 && rows[n - 1][..5] == key[..5]);
        secondary += usize::from(site.secondary);
        states[usize::from(metadata >> 2)] += 1;
        let w = floor_window(host, i16::from(index));
        assert_eq!(site.active, w);
        assert_eq!(
            w.is_some(),
            matches!(metadata >> 2, 0 | 5) && flags & 12 != 0
        );
        if let Some(w) = w {
            active += 1;
            if metadata >> 2 == 5 {
                assert_eq!(site.condition, WindowCondition::Mutable);
                assert!(w.sides.opposite_clear && !site.landing.opposite_clear);
                let tile = crate::furniture::Address {
                    square: w.sides.opposite,
                    object: 1,
                };
                assert!(
                    crate::furniture::allowed(tile)
                        || crate::furniture::blocks_glass(tile).is_some()
                );
            } else {
                assert_eq!(site.condition, WindowCondition::Intact);
            }
            assert_eq!(w.sides.opposite[2], z);
            assert_eq!(w.curtain.is_some(), flags & 128 != 0);
            assert!(!site.landing.host_clear || w.sides.host_clear);
            assert!(!site.landing.opposite_clear || w.sides.opposite_clear);
            if let Some(inside) = w.indoor {
                assert!(w.operable && (inside.host_clear || inside.opposite_clear));
                assert!(!inside.host_clear || w.sides.host_clear);
                assert!(!inside.opposite_clear || w.sides.opposite_clear);
                indoor += 1;
            }
        }
        let next = rows
            .get(n + 1)
            .is_some_and(|next| next[..5] == key[..5] && next[5] == index + 1);
        assert_eq!(window_placement(host, i16::from(index) + 1).is_some(), next);
        counts[if z < 0 {
            0
        } else if z == 0 {
            1
        } else {
            2
        }] += 1;
    }
    assert_eq!(counts, [137, 29632, 46872]);
    assert_eq!(indoor, 30592);
    assert_eq!(states, [74871, 378, 302, 852, 0, 238, 0]);
    assert_eq!((secondary, active), (96, 69223));
    assert_eq!(
        floor_window([772, 9775, -1], 1).unwrap().sides.opposite,
        [772, 9774, -1]
    );
    assert!(floor_window([772, 9775, -1], 1).unwrap().indoor.is_none());
    assert!(
        !floor_window([427, 9795, 1], 2)
            .unwrap()
            .sides
            .opposite_clear
    );
    assert!(floor_window([427, 9795, 257], 2).is_none());
}

/// Bounds the replay cursor across all supported stories of each chunk.
///
/// # Panics
///
/// Fails if replay cannot fit even with two slots reserved for every
/// legacy window including panes which never activate a curtain.
#[test]
fn multilevel_window_replay_fits_mask() {
    let mut budget = std::collections::HashMap::<_, usize>::new();
    let mut add = |a, b, c, d, slots| {
        let chunk = [
            u16::from_be_bytes([a, b]) / 8,
            u16::from_be_bytes([c, d]) / 8,
        ];
        *budget.entry(chunk).or_default() += slots;
    };
    for &[a, b, c, d, _] in WINDOWS.iter().chain(SIDES).chain(FACADES) {
        add(a, b, c, d, 2);
    }
    for &[a, b, c, d, _, _, flags, _] in include_bytes!("../../data/window-floors.bin")
        .as_chunks::<8>()
        .0
    {
        if flags & 64 != 0 {
            add(a, b, c, d, 1 + usize::from(flags & 128 != 0));
        }
    }
    assert!(budget.values().all(|&count| count <= 128));
}

/// Every glass report identifies at most one supported pane on the same level.
///
/// # Panics
///
/// Fails on an ambiguous landing, invalid host or mismatched object index.
#[test]
fn window_landings_are_unique() {
    let mut landings = std::collections::HashSet::new();
    let mut beds = 0;
    assert_eq!(
        WINDOWS.len() * 5,
        include_bytes!("../../data/windows.bin").len()
    );
    assert!(WINDOWS.windows(2).all(|rows| rows[0][..4] < rows[1][..4]));
    for &[a, b, c, d, _] in WINDOWS {
        let host = [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            0,
        ];
        let glass = match window_landing(host, 2).unwrap() {
            Landing::Clear(tile) => {
                assert_eq!(window_glass(host, 2), Some(tile));
                tile
            }
            Landing::Bed(tile) => {
                assert_eq!(window_glass(host, 2), None);
                beds += 1;
                tile
            }
        };
        assert!(landings.insert(glass));
        separate_object(host, 2);
        assert!(!crate::furniture::allowed(crate::furniture::Address {
            square: glass,
            object: 1
        }));
    }
    assert_eq!(beds, 676);
    assert_eq!(landings.len() - beds, 19162);
    assert_eq!(
        window_landing([10758, 10267, 0], 2),
        Some(Landing::Bed([10757, 10267, 0]))
    );
    assert_eq!(
        window_landing([691, 9862, 0], 2),
        Some(Landing::Bed([691, 9861, 0]))
    );
    assert_eq!(window_landing([10758, 10267, 0], 1), None);
    assert_eq!(window_landing([10758, 10267, 1], 2), None);
    assert_eq!(window_glass([10774, 10270, 0], 2), Some([10773, 10270, 0]));
    assert_eq!(window_glass([10767, 10277, 0], 2), Some([10767, 10276, 0]));
    for index in [-1, 0, 1, 3, 32767] {
        assert_eq!(window_glass([10774, 10270, 0], index), None);
    }
    for host in [
        [10774, 10270, 1],
        [10774, 10270, -1],
        [10775, 10270, 0],
        [65536, 0, 0],
        [0, -1, 0],
    ] {
        assert_eq!(window_glass(host, 2), None);
    }
}

/// Checks the two extra-actions addresses and the exact slot of the rugged pane.
///
/// # Panics
///
/// Fails if the curtain or frame becomes a pane or if either side is reversed.
#[test]
fn two_sided_window_addresses() {
    let dresser = [10766, 10273, 0];
    assert_eq!(
        pane(dresser, 3),
        Some(Pane {
            opposite: [10765, 10273, 0],
            host_clear: false,
            opposite_clear: true,
        })
    );
    for index in [-1, 0, 1, 2, 4, i16::MAX] {
        assert_eq!(pane(dresser, index), None);
    }
    assert_eq!(
        pane([10774, 10275, 0], 2),
        Some(Pane {
            opposite: [10773, 10275, 0],
            host_clear: true,
            opposite_clear: false,
        })
    );
    assert_eq!(
        pane([6219, 5443, 0], 3),
        Some(Pane {
            opposite: [6219, 5442, 0],
            host_clear: false,
            opposite_clear: false,
        })
    );
    for host in [
        [10766, 10273, 1],
        [10766, 10273, -1],
        [-1, 10273, 0],
        [10766, 65536, 0],
    ] {
        assert_eq!(pane(host, 3), None);
    }
}

/// Checks both sides of every known pane and preserves the legacy landing set.
///
/// # Panics
///
/// Fails on an overlapping extension, an unknown flag or a mismatched object index.
#[test]
fn supplemental_panes_have_exclusive_endpoints() {
    let mut occupied = std::collections::HashSet::new();
    let host = |[a, b, c, d, _]: [u8; 5]| {
        [
            i32::from(u16::from_be_bytes([a, b])),
            i32::from(u16::from_be_bytes([c, d])),
            0,
        ]
    };
    for &row in WINDOWS {
        let tile = host(row);
        let both = pane(tile, 2).unwrap();
        let landing = window_landing(tile, 2).unwrap();
        assert!(both.host_clear);
        assert_eq!(both.opposite_clear, matches!(landing, Landing::Clear(_)));
        assert_eq!(
            both.opposite,
            match landing {
                Landing::Bed(at) | Landing::Clear(at) => at,
            }
        );
        assert!(pane(tile, 3).is_none());
        occupied.extend([tile, both.opposite]);
    }
    assert_eq!(
        SIDES.len() * 5,
        include_bytes!("../../data/pane-sides.bin").len()
    );
    assert!(SIDES.windows(2).all(|p| p[0][..4] < p[1][..4]));
    let mut combinations = [0; 4];
    let mut rugs = 0;
    for &row @ [_, _, _, _, flags] in SIDES {
        let tile @ [x, y, z] = host(row);
        assert_eq!(window_landing(tile, 2), None);
        let index = if flags & 16 != 0 {
            rugs += 1;
            3
        } else {
            2
        };
        let both = pane(tile, index).unwrap();
        assert_eq!(pane(tile, 5 - index), None);
        assert_eq!(
            both.opposite,
            match flags & 3 {
                1 => [x - 1, y, z],
                2 => [x, y - 1, z],
                _ => panic!("missing pane direction"),
            }
        );
        separate_object(tile, index);
        for at in [tile, both.opposite] {
            assert!(occupied.insert(at));
            assert!(!crate::furniture::allowed(crate::furniture::Address {
                square: at,
                object: 1
            }));
        }
        combinations[usize::from(!both.host_clear) + 2 * usize::from(!both.opposite_clear)] += 1;
    }
    assert_eq!(rugs, 363);
    assert_eq!(combinations, [1737, 5511, 702, 106]);
}

/// Checks the generated wall between the upper wardrobe and the neighboring room.
///
/// # Panics
///
/// Fails on crossing the south wall, blocking the wardrobe itself or ignoring
/// the same wall in the reverse direction.
#[test]
fn both_ends_and_corners_of_a_wall() {
    let wardrobe = [10605, 9964, 1];
    let actor = [10605.5, 9964.5, 1.0];
    for x in [10604_u16, 10605, 10606] {
        for y in [9963_u16, 9964, 9965] {
            let adjacent = [f32::from(x) + 0.75, f32::from(y) + 0.25, 1.0];
            assert_eq!(reachable(adjacent, wardrobe), y != 9965);
            assert_eq!(reachable(actor, [i32::from(x), i32::from(y), 1]), y != 9965);
        }
    }
    // The bare destination uses the furniture index, independent of the box's origin.
    assert!(!reachable([10609.0, 9965.0, 1.0], [10609, 9964, 1]));
    assert!(reachable([10609.0, 9963.0, 1.0], [10609, 9964, 1]));
    assert!(!reachable([282.75, 9823.0, -0.5], [283, 9823, -1]));
    assert!(reachable([283.0, 9823.0, -0.5], [283, 9823, -1]));
}

/// Checks distance-only fallback and coordinate validation before catalog access.
///
/// # Panics
///
/// Fails on an invalid observation, a distant move or a valid in-range fallback.
#[test]
fn bounds_and_unindexed_floor_items() {
    let tile = [1200, 3400, 0];
    assert!(reachable([1199.0, 3401.99, 0.75], tile));
    assert!(!reachable([1198.99, 3400.0, 0.0], tile));
    assert!(!reachable([1200.0, 3402.0, 0.0], tile));
    assert!(!reachable([1200.0, 3400.0, -0.01], tile));
    assert!(!reachable([0.0, -0.01, 0.0], [0, 0, 0]));
    assert!(!reachable([65536.0, 0.0, 0.0], [65535, 0, 0]));
    assert!(!reachable([0.0, 0.0, 0.0], [-1, 0, 0]));
    assert!(!reachable([0.0, 65535.0, 0.0], [0, 65536, 0]));
    assert!(!reachable([0.0, 0.0, 32.0], [0, 0, 32]));
    assert!(!reachable([0.0, 0.0, -33.0], [0, 0, -33]));
    for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, f32::MAX] {
        for axis in 0..3 {
            let mut actor = [1200.0, 3400.0, 0.0];
            actor[axis] = value;
            assert!(!reachable(actor, tile));
        }
    }
}

/// Confirms every compartment and furniture candidate shares its square's mask.
///
/// # Panics
///
/// Fails on a duplicate with contradictory geometry or a misaligned address set.
#[test]
fn every_duplicate_has_identical_geometry() {
    let map = storage::catalog().unwrap();
    let keys = map
        .rows
        .iter()
        .map(|row| &row[..5])
        .chain(map.sites.iter().map(|row| &row[..5]));
    for (key, &expected) in keys.zip(MASKS) {
        let [a, b, c, d, z] = *key else {
            panic!("invalid catalog prefix")
        };
        assert_eq!(
            mask(
                map,
                u16::from_be_bytes([a, b]),
                u16::from_be_bytes([c, d]),
                i8::from_be_bytes([z])
            ),
            Some(expected)
        );
    }
}

/// Checks all scanner-confirmed single door identities against static eligibility.
///
/// # Panics
///
/// Fails on a missing interior side, an illegitimate exterior opening,
/// a mismatched ordinal, an invalid orientation or a changed initial state.
#[test]
fn single_door_eligibility() {
    let index = storage::catalog().unwrap();
    assert_eq!(index.doors.len(), 77_937);
    let mut counts = [0; 3];
    for &[a, b, c, d, level, object, flags] in &index.doors {
        let x = i32::from(u16::from_be_bytes([a, b]));
        let y = i32::from(u16::from_be_bytes([c, d]));
        let z = i32::from(i8::from_be_bytes([level]));
        let address = [x, y, z];
        let ordinal = i16::from(object);
        assert!(map_door(address, ordinal + 1).is_none());
        let door = map_door(address, ordinal);
        let clear = flags & 16 != 0;
        let inside = flags & 12 != 0;
        let placed_open = flags & 32 != 0;
        assert_eq!(door.is_some(), clear && (inside || placed_open));
        if let Some(door) = door {
            let other = match flags & 3 {
                1 => [x - 1, y, z],
                2 => [x, y - 1, z],
                _ => panic!("missing door axis"),
            };
            assert_eq!(door.opposite, other);
            assert_eq!(door.host_room, flags & 4 != 0);
            assert_eq!(door.opposite_room, flags & 8 != 0);
            assert_eq!(door.initially_open, placed_open);
            counts[0] += 1;
            counts[1] += usize::from(inside);
            counts[2] += usize::from(placed_open);
        }
    }
    assert_eq!(counts, [73_067, 72_966, 132]);
}

/// Checks all room spans, the basement and upper limits and the original movement samples.
///
/// # Panics
///
/// Fails on a lost endpoint, a false positive at an excluded plant or an invalid lookup.
#[test]
fn indoor_surface_runs() {
    let index = storage::catalog().unwrap();
    assert_eq!(index.runs.len(), 152_120);
    let mut positions = 0;
    for &[level, a, b, c, d, extent] in &index.runs {
        let x = f32::from(u16::from_be_bytes([c, d]));
        let y = f32::from(u16::from_be_bytes([a, b]));
        let z = f32::from(i8::from_be_bytes([level]));
        assert!(indoor_floor([x, y, z]));
        assert!(indoor_floor([x + f32::from(extent) + 0.875, y + 0.875, z]));
        positions += u32::from(extent) + 1;
    }
    assert_eq!(positions, 1_805_382);
    for position in [
        [5564.5, 12430.5, -17.],
        [12780.5, 1536.5, 27.],
        [10770.5, 10271.5, 0.],
    ] {
        assert!(indoor_floor(position));
    }
    for position in [
        [11307., 6668., 0.],
        [7975., 11398., 0.],
        [7982., 11398., 0.],
        [7975., 11406., 0.],
        [7979., 11400., 0.],
        [10770.5, 10271.5, 0.25],
        [0., 0., 32.],
        [f32::NAN, 0., 0.],
        [0., f32::INFINITY, 0.],
    ] {
        assert!(!indoor_floor(position));
    }
}
