//! Captured no-Steam player state, including conditional injury and experience fields.
mod coverage;

use protocol::{
    connected::OnlineId,
    vitals::{Error, Fields, Snapshot, State},
};

/// Captured server envelopes grouped by the fields expected for each wire length.
const CASES: &[&[u8]] = &[
    include_bytes!("fixtures/vitals/27-n17244.bin"),
    include_bytes!("fixtures/vitals/27-n28883.bin"),
    include_bytes!("fixtures/vitals/27-n31934.bin"),
    include_bytes!("fixtures/vitals/28-n9226.bin"),
    include_bytes!("fixtures/vitals/28-n28883.bin"),
    include_bytes!("fixtures/vitals/28-n17244.bin"),
    include_bytes!("fixtures/vitals/28-n22850.bin"),
    include_bytes!("fixtures/vitals/167-n33.bin"),
    include_bytes!("fixtures/vitals/167-n12681.bin"),
    include_bytes!("fixtures/vitals/167-m4898.bin"),
    include_bytes!("fixtures/vitals/167-m5298.bin"),
    include_bytes!("fixtures/vitals/167-m6572.bin"),
    include_bytes!("fixtures/vitals/167-n14602.bin"),
    include_bytes!("fixtures/vitals/168-n33.bin"),
    include_bytes!("fixtures/vitals/169-n18.bin"),
    include_bytes!("fixtures/vitals/169-n10152.bin"),
    include_bytes!("fixtures/vitals/170-n31.bin"),
    include_bytes!("fixtures/vitals/171-n33.bin"),
    include_bytes!("fixtures/vitals/171-n9456.bin"),
    include_bytes!("fixtures/vitals/171-n24749.bin"),
    include_bytes!("fixtures/vitals/172-m461.bin"),
    include_bytes!("fixtures/vitals/172-m8112.bin"),
    include_bytes!("fixtures/vitals/172-m10594.bin"),
    include_bytes!("fixtures/vitals/172-n38.bin"),
    include_bytes!("fixtures/vitals/172-n33.bin"),
    include_bytes!("fixtures/vitals/172-n14606.bin"),
    include_bytes!("fixtures/vitals/172-n24398.bin"),
    include_bytes!("fixtures/vitals/172-n45489.bin"),
];

/// Verifies independent observations for each state at its original `length`.
///
/// # Panics
///
/// Fails on an unexpected branch, wrong field order or incorrect optional sections.
fn check(state: &State, length: usize) {
    match state {
        State::StatsDelta { mask, values } => {
            assert_eq!(length, 9 + 4 * values.len());
            assert!(matches!(
                (*mask, length),
                (8, 13) | (0xa1098, 33) | (0xa029a, 37)
            ));
        }
        State::Fields(Fields::EmptyLists) => assert_eq!(length, 18),
        State::Fields(Fields::Main(_)) => assert_eq!(length, 44),
        State::Fields(Fields::Fitness(f)) => {
            assert_eq!((f.increase.len(), f.timers.len()), (3, 3));
            assert_eq!(f.regularity.len(), f.exercises.len());
            assert!(matches!((length, f.exercises.len()), (118, 1) | (146, 2)));
            assert_eq!(f.exercises[0].1, 1000);
        }
        State::Damage(damage) => {
            let wounds = damage
                .parts
                .iter()
                .filter(|part| part.infection.is_some())
                .count();
            let bandages = damage
                .parts
                .iter()
                .filter(|part| part.bandage.is_some())
                .count();
            assert_eq!(length, 2353 + wounds * 4 + bandages * 16);
            assert_eq!(
                damage.max_weight,
                match length {
                    2361 | 2365 => 11,
                    2369 => 9,
                    _ => 12,
                }
            );
            assert_eq!(damage.thermal[0], 37.0);
        }
        State::Stats {
            stats, nutrition, ..
        } => {
            assert_eq!(length, 163);
            assert_eq!(stats[3], 1.0);
            assert_eq!(nutrition[4], 80.0);
        }
        State::Health(parts) => {
            assert_eq!(length, 73);
            assert!(parts.iter().filter(|&&v| v < 100.0).count() <= 1);
        }
        State::Injuries(values) => {
            assert_eq!(length, 25);
            assert_eq!(*values, [0.01, 1.0, 0.0, 0.8, 0.65]);
        }
        State::Effects {
            sleeping, pills, ..
        } => {
            assert_eq!(length, 41);
            assert!(
                matches!((*sleeping, *pills), ([0.0, 0.0], 0) | ([6600.0, 0.1], 1))
                    || (sleeping[0] < 0.0 && sleeping[1] == 0.0 && *pills == 1)
            );
        }
        State::Xp(xp) => {
            let counts = (xp.traits.len(), xp.experience.len(), xp.levels.len());
            assert!(matches!(
                (length, counts),
                (87, (0, 2, 2))
                    | (98 | 102, (0, 3, 2))
                    | (113, (0, 4, 2))
                    | (128, (0, 5, 2))
                    | (140, (0, 6, 2))
                    | (150, (1, 6, 2))
                    | (165, (1, 6, 3))
            ));
            assert!(xp.experience.iter().any(|(name, _)| name == "Fitness"));
            assert!(xp.levels.iter().any(|(name, _)| name == "Strength"));
        }
    }
}

/// Checks complete envelopes against the reference fields in both recordings.
///
/// # Errors
///
/// Propagates any unexpected rejection of a supported observation.
///
/// # Panics
///
/// Fails if an ID, a field or an encoded byte differs from the sanitized observation.
#[test]
fn captured_states() -> Result<(), Error> {
    for &body in CASES {
        let snapshot = Snapshot::decode(body)?;
        assert_eq!(snapshot.player, OnlineId(4));
        check(&snapshot.state, body.len());
        assert_eq!(snapshot.encode()?, body);
        coverage::record(body);
    }
    Ok(())
}

/// Rejects incomplete and oversized records for every supported shape.
///
/// # Panics
///
/// Fails if a shorter prefix, extra byte or unsupported player ID is accepted.
#[test]
fn framing() {
    for &body in CASES {
        for end in 0..body.len() {
            assert!(Snapshot::decode(&body[..end]).is_err());
        }
        assert!(Snapshot::decode(&[body, &[0]].concat()).is_err());
        let mut bad = body.to_vec();
        bad[3] = 4;
        assert!(Snapshot::decode(&bad).is_err());
    }
}

/// Exercises host and wire bounds across masks, health, temperature and XP.
///
/// # Errors
///
/// Propagates an unexpected rejection of the original XP example.
///
/// # Panics
///
/// Fails if malformed variable data or invalid generated state is accepted.
#[test]
fn invalid_states() -> Result<(), Error> {
    for (body, offset, value) in [
        (&include_bytes!("fixtures/vitals/27-n17244.bin")[..], 8, 1),
        (include_bytes!("fixtures/vitals/28-n9226.bin"), 5, 64),
        (include_bytes!("fixtures/vitals/28-n17244.bin"), 6, 255),
        (include_bytes!("fixtures/vitals/167-n33.bin"), 13, 2),
        (
            include_bytes!("fixtures/vitals/167-n33.bin"),
            2353 - 720 - 1,
            0,
        ),
        (
            include_bytes!("fixtures/vitals/167-n33.bin"),
            2353 - 680,
            255,
        ),
        (include_bytes!("fixtures/vitals/168-n33.bin"), 129, 3),
        (include_bytes!("fixtures/vitals/169-n18.bin"), 5, 255),
        (include_bytes!("fixtures/vitals/172-m461.bin"), 5, 255),
        (include_bytes!("fixtures/vitals/172-m461.bin"), 21, 255),
        (include_bytes!("fixtures/vitals/172-m461.bin"), 86, 1),
    ] {
        let mut damaged = body.to_vec();
        damaged[offset] = value;
        assert!(Snapshot::decode(&damaged).is_err(), "offset {offset}");
    }
    let Snapshot {
        player,
        state: State::Xp(mut xp),
    } = Snapshot::decode(include_bytes!("fixtures/vitals/172-m461.bin"))?
    else {
        panic!("expected XP");
    };
    xp.experience.push(xp.experience[0].clone());
    assert!(
        Snapshot {
            player,
            state: State::Xp(xp)
        }
        .encode()
        .is_err()
    );
    assert!(
        Snapshot {
            player,
            state: State::Health([101.0; 17])
        }
        .encode()
        .is_err()
    );
    assert!(
        Snapshot {
            player,
            state: State::Injuries([f32::NAN; 5])
        }
        .encode()
        .is_err()
    );
    Ok(())
}
