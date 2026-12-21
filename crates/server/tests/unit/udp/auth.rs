//! Admission state and delivery checks using a confirmed synthetic transport.
use super::*;
use net::Session;
use protocol::raknet::{
    Channel, DataFlag, Datagram, DatagramId, Delivery, Order, OrderIndex, Record, ReliableIndex,
    ServerGuid,
};
use std::net::SocketAddrV4;

/// Receives the next login from `jobs`.
///
/// # Panics
///
/// Fails on an absent or unexpected database request.
fn login_job(jobs: &mut mpsc::Receiver<Work>) -> Job {
    let Work::Login(job) = jobs.try_recv().unwrap() else {
        panic!()
    };
    job
}

/// Shared sanitized fixtures from the two reference joins.
macro_rules! fixture {
    ($name:literal) => {
        include_bytes!(concat!(
            "../../../../protocol/tests/fixtures/",
            $name,
            ".bin"
        ))
    };
}

/// Creates an admitted transport without a game account, with a 40 ms RTT.
///
/// # Panics
///
/// Fails if the captured handshake cannot be completed.
fn peer() -> Peer {
    let mut session = Session::new(
        ServerGuid([1; 8]),
        "192.0.2.1:16261".parse().unwrap(),
        "192.0.2.2:30000".parse().unwrap(),
        [SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0); 10],
    );
    for body in [
        fixture!("request1").as_slice(),
        fixture!("request2"),
        fixture!("request"),
    ] {
        session.receive(body, *b"srv-time").unwrap();
    }
    let incoming = Datagram::Data {
        flag: DataFlag::Flag84,
        sequence: DatagramId(1),
        records: vec![Record {
            delivery: Delivery::Ordered {
                reliable: ReliableIndex(1),
                order: Order {
                    channel: Channel(0),
                    index: OrderIndex(0),
                },
            },
            fragment: None,
            body: fixture!("incoming-body"),
        }],
    }
    .encode()
    .unwrap();
    session.receive(&incoming, *b"srv-time").unwrap();
    session
        .receive_at(fixture!("ack"), Duration::from_millis(40))
        .unwrap();
    Peer {
        started: Instant::now(),
        session,
        span: tracing::Span::none(),
        admission: Admission::Waiting,
        accepted_at: None,
        confirmation_rtt: None,
        login_deadline: Instant::now() + Duration::from_secs(30),
    }
}

/// Replaces the inert credential with a fixed synthetic Build 42 comparison value.
fn sample() -> Vec<u8> {
    let mut body = fixture!("login").to_vec();
    body[13..73].copy_from_slice(b"$2a$12$O/BFHoDFPrfFaNPAACmWpuPk8jXxHevttuG7mgr.MsPkJd1TvqylG");
    body
}

/// Wire policy precedes queue admission, including strict rejection of unsupported methods.
///
/// # Panics
///
/// Fails if any rejected input reaches the database worker.
#[test]
fn rejects_before_hashing() {
    let (mut gate, mut jobs) = Gate::new(Auth::default());
    let peer = peer();
    let ip = Ipv4Addr::LOCALHOST;
    for (offset, byte, expected) in [
        (85, 2, Reject::WrongAuthenticationMethod),
        (5, b'.', Reject::InvalidUsername),
        (13, b'X', Reject::InvalidUsernamePassword),
        (75, b'3', Reject::Version("32.23.0".into())),
        (75, b'#', Reject::Denied),
    ] {
        let mut bytes = sample();
        bytes[offset] = byte;
        assert_eq!(
            gate.start(&peer, ip, &bytes, std::iter::empty()).err(),
            Some(expected)
        );
    }
    let mut empty = sample();
    empty.drain(13..73);
    empty[12] = 0;
    assert_eq!(
        gate.start(&peer, ip, &empty, std::iter::empty()).err(),
        Some(Reject::UserPasswordRequired)
    );
    gate.policy.ping_limit_ms = 39;
    assert_eq!(
        gate.start(&peer, ip, &sample(), std::iter::empty()).err(),
        Some(Reject::Ping)
    );
    assert!(matches!(
        jobs.try_recv(),
        Err(mpsc::error::TryRecvError::Empty)
    ));
}

/// In-flight checks reserve both username and slot until cancellation or disconnect.
///
/// # Panics
///
/// Fails on duplicate admission, lost cancellation or stale worker reply.
#[test]
fn reservations() {
    let (mut gate, mut jobs) = Gate::new(Auth {
        max_players: 1,
        ..Auth::default()
    });
    let ip = Ipv4Addr::LOCALHOST;
    let mut first = peer();
    let second = peer();
    let mut bytes = sample();
    first.admission = gate.start(&first, ip, &bytes, std::iter::empty()).unwrap();
    let pending = login_job(&mut jobs);
    bytes[5] = b't';
    assert_eq!(
        gate.start(&second, ip, &bytes, [&first].into_iter()).err(),
        Some(Reject::AlreadyConnected)
    );
    bytes[5] = b'A';
    assert_eq!(
        gate.start(&second, ip, &bytes, [&first].into_iter()).err(),
        Some(Reject::ServerFull)
    );
    drop(first);
    assert!(pending.reply.is_closed());
    let mut next = second;
    next.admission = gate.start(&next, ip, &bytes, std::iter::empty()).unwrap();
    login_job(&mut jobs)
        .reply
        .send(Ok(Grant {
            player: PlayerId(5),
            registered: false,
        }))
        .unwrap();
    assert!(next.poll_login().unwrap().is_empty());
    assert_eq!(next.player(), Some(PlayerId(5)));
}

/// A refusal is reliable unordered and precedes its ordered disconnect.
///
/// # Panics
///
/// Fails on premature disconnect, missing ACK handling or late login acceptance.
#[test]
fn denial_ack() {
    let mut peer = peer();
    let out = peer.deny(Reject::InvalidUsernamePassword).unwrap();
    let Datagram::Data {
        records, sequence, ..
    } = Datagram::decode(&out[0]).unwrap()
    else {
        panic!()
    };
    assert_eq!(records[0].body, fixture!("denied-password"));
    assert!(matches!(records[0].delivery, Delivery::Reliable(_)));
    assert!(peer.poll_login().unwrap().is_empty());
    let ack = Datagram::Ack(protocol::raknet::Ack {
        first: sequence,
        last: sequence,
    })
    .encode()
    .unwrap();
    peer.session.receive(&ack, [0; 8]).unwrap();
    assert_eq!(peer.poll_login().unwrap().len(), 1);
    assert_eq!(peer.session.phase(), Phase::Closing);
}

/// Attempt limits expire, pending checks time out and queued work remains bounded.
///
/// # Panics
///
/// Fails on a leaked slot, a missed limit or a stale result that grants access.
#[test]
fn budgets() {
    let ip = Ipv4Addr::LOCALHOST;
    let (mut gate, mut jobs) = Gate::new(Auth {
        attempts_per_minute: 1,
        ..Auth::default()
    });
    let now = Instant::now();
    gate.permit(ip, now).unwrap();
    assert_eq!(gate.permit(ip, now), Err(Reject::Busy));
    gate.permit(ip, now + Duration::from_secs(60)).unwrap();
    gate.policy.attempts_per_minute = 30;
    let mut test = peer();
    test.admission = gate
        .start(&test, ip, &sample(), std::iter::empty())
        .unwrap();
    test.login_deadline = Instant::now();
    assert_eq!(test.poll_login().unwrap().len(), 1);
    assert!(login_job(&mut jobs).reply.is_closed());
    let other = peer();
    for _ in 0..16 {
        gate.start(&other, ip, &sample(), std::iter::empty())
            .unwrap();
    }
    assert_eq!(
        gate.start(&other, ip, &sample(), std::iter::empty()).err(),
        Some(Reject::Busy)
    );
}

/// Concurrent reservations own distinct slots. Released slots are reused.
///
/// # Panics
///
/// Fails if authentication changes or duplicates a reserved slot.
#[test]
fn connection_slots() {
    let (mut gate, mut jobs) = Gate::new(Auth::default());
    let mut first = peer();
    let mut second = peer();
    let ip = Ipv4Addr::LOCALHOST;
    first.admission = gate
        .start(&first, ip, &sample(), std::iter::empty())
        .unwrap();
    let _job = login_job(&mut jobs);
    let mut bytes = sample();
    bytes[5] = b'B';
    second.admission = gate
        .start(&second, ip, &bytes, [&first].into_iter())
        .unwrap();
    login_job(&mut jobs)
        .reply
        .send(Ok(Grant {
            player: PlayerId(2),
            registered: false,
        }))
        .unwrap();
    second.poll_login().unwrap();
    let Admission::Authorized { ref transfer, .. } = second.admission else {
        panic!()
    };
    assert_eq!(transfer.slot, Slot(1));
    drop(first);
    let third = peer();
    assert!(matches!(
        gate.start(&third, ip, &sample(), [&second].into_iter()),
        Ok(Admission::Checking { slot: Slot(0), .. })
    ));
}

/// The profile boundary opens only after region ACKs and all details submissions.
///
/// # Panics
///
/// Fails on early profile acceptance, lost delivery credit or repeated admission.
#[test]
fn world_delivery() {
    use protocol::world::{ConnectionDetails, Dictionary, InitialState};
    let names = vec!["item".to_owned(); 250];
    let details = ConnectionDetails {
        capacity: 2,
        options: &[],
        sandbox: &[],
        state: &InitialState {
            reset_id: 1,
            last_wipe: 2,
            frequency: 90000,
            berry: "Base.BerryGeneric2".into(),
            mushroom: "Base.MushroomGeneric3".into(),
        },
        dictionary: Dictionary {
            items: &names,
            entities: &[],
            objects: &[],
            sprites: &[],
            overlays: &[],
        },
    }
    .encode()
    .unwrap();
    let region = protocol::world::spawn_region(
        protocol::login::RegionId(1),
        "Map",
        &[("job".into(), vec![[1, 2, 0]])],
    )
    .unwrap();
    let world = crate::bootstrap::Bootstrap {
        regions: vec![region],
        details,
        capacity: 2,
    };
    let mut session = peer().session;
    let mut transfer = Transfer::new(Slot(1));
    let mut out = Vec::new();
    transfer.poll(&world, &mut session, &mut out).unwrap();
    let Datagram::Data { sequence, .. } = Datagram::decode(&out[0]).unwrap() else {
        panic!()
    };
    out.clear();
    transfer.poll(&world, &mut session, &mut out).unwrap();
    assert!(out.is_empty());
    assert!(transfer.receive(fixture!("profile-zero")).is_err());
    let ack = Datagram::Ack(protocol::raknet::Ack {
        first: sequence,
        last: sequence,
    })
    .encode()
    .unwrap();
    session.receive(&ack, [0; 8]).unwrap();
    transfer.poll(&world, &mut session, &mut out).unwrap();
    assert_eq!(out.len(), world.details.count());
    transfer.receive(fixture!("details-client")).unwrap();
    transfer.receive(fixture!("profile-zero")).unwrap();
    assert!(transfer.receive(fixture!("login")).is_err());
    out.clear();
    transfer.poll(&world, &mut session, &mut out).unwrap();
    assert!(out.is_empty());
}

/// Only a terminal empty response opens the queue, for both captured rosters.
///
/// # Errors
///
/// Propagates transport, resource preparation and message decoding failures.
///
/// # Panics
///
/// Fails on an early admission, missing database work or incorrect ordering.
#[test]
fn roster_before_queue() -> anyhow::Result<()> {
    use crate::{bootstrap::Content, profiles::Answer, udp::join::Join};
    let media: Vec<_> = (0..352)
        .map(|id| format!("00000000-0000-0000-0000-{id:012x}"))
        .collect();
    let content = Content {
        resources: protocol::loading::Resources::new(1, &media)?,
        definitions: Default::default(),
        spawns: vec![],
        station: vec![],
        fishing: vec![],
        reset_id: 1,
    };
    for (present, skip_end) in [(false, false), (true, false), (true, true)] {
        let (gate, mut jobs) = Gate::new(Auth::default());
        let mut session = peer().session;
        let mut join = Join::default();
        let mut out = Vec::new();
        let player = PlayerId(3);
        assert!(join.receive(fixture!("queue")).is_err());
        join.receive(fixture!("profile-zero"))?;
        join.poll(&gate, player, &content, &mut session, &mut out)?;
        assert!(out.is_empty());
        let Work::Profile(job) = jobs.try_recv()? else {
            panic!()
        };
        assert_eq!(job.player, player);
        assert_eq!(job.reset_id, content.reset_id);
        assert!(job.create.is_none());
        let packet = if present {
            fixture!("present-zero").to_vec()
        } else {
            fixture!("absent-zero").to_vec()
        };
        assert!(job.result.send(Answer::Profile { packet, present }).is_ok());
        join.poll(&gate, player, &content, &mut session, &mut out)?;
        assert!(!out.is_empty());
        out.clear();
        if present && !skip_end {
            join.receive(fixture!("profile-one"))?;
        }
        join.receive(fixture!("queue"))?;
        let result = join.poll(&gate, player, &content, &mut session, &mut out);
        if skip_end {
            assert!(matches!(result, Err(SessionError::Unexpected)));
            assert!(out.is_empty());
            continue;
        }
        result?;
        assert_eq!(out.len(), 1 + usize::from(present));
        for (i, wire) in out.iter().enumerate() {
            let Datagram::Data { records, .. } = Datagram::decode(wire)? else {
                panic!()
            };
            assert_eq!(records.len(), 1);
            let expected: &[u8] = if i == 0 && present {
                fixture!("absent-one")
            } else {
                fixture!("immediate")
            };
            assert_eq!(records[0].body, expected);
            assert!(matches!(
                records[0].delivery,
                Delivery::Ordered {
                    order: Order {
                        channel: Channel(0),
                        ..
                    },
                    ..
                }
            ));
        }
        join.receive(fixture!("queue"))?;
        assert!(matches!(
            join.poll(&gate, player, &content, &mut session, &mut out),
            Err(SessionError::Unexpected)
        ));
    }
    Ok(())
}

/// Exercises a new editor submission and a second session against the same SQLite world.
///
/// # Errors
///
/// Propagates startup, persistence, resource, transport and decoding failures.
///
/// # Panics
///
/// Fails on a missing save, a changed profile, a skipped queue stage or lost completion.
#[test]
fn standalone_character_lifecycle() -> anyhow::Result<()> {
    use crate::{bootstrap, profiles, settings::Settings, udp::join::Join};
    use protocol::{profile::Reply, raknet::Ack};
    let db = Connection::open_in_memory()?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON;
        CREATE TABLE players(id INTEGER PRIMARY KEY, username TEXT NOT NULL);
        INSERT INTO players VALUES(1,'Tester');",
    )?;
    profiles::initialize(&db)?;
    let mut saved = Vec::new();
    for returning in [false, true] {
        let world = bootstrap::prepare(&Settings::default(), &db)?;
        let (gate, mut jobs) = Gate::new(Auth::default());
        let mut session = peer().session;
        let mut join = Join::default();
        let mut request = |body: &[u8]| -> anyhow::Result<Vec<u8>> {
            join.receive(body)?;
            let mut out = Vec::new();
            join.poll(&gate, PlayerId(1), &world.content, &mut session, &mut out)?;
            if let Ok(work) = jobs.try_recv() {
                let Work::Profile(job) = work else { panic!() };
                assert!(out.is_empty());
                job.run(&db);
                join.poll(&gate, PlayerId(1), &world.content, &mut session, &mut out)?;
            }
            let mut response = Vec::new();
            for wire in out {
                let Datagram::Data {
                    records, sequence, ..
                } = Datagram::decode(&wire)?
                else {
                    panic!()
                };
                for record in records {
                    response.extend_from_slice(record.body);
                }
                let ack = Datagram::Ack(Ack {
                    first: sequence,
                    last: sequence,
                })
                .encode()?;
                session.receive(&ack, [0; 8])?;
            }
            Ok(response)
        };
        let primary = request(fixture!("profile-zero"))?;
        if returning {
            let Reply::Present {
                position,
                name,
                character,
            } = Reply::decode(&primary)?
            else {
                panic!()
            };
            assert_eq!(name, "Tester");
            assert_eq!(position, [10770.5, 10271.5, 0.0]);
            assert_eq!(character, saved);
            assert_eq!(request(fixture!("profile-one"))?, fixture!("absent-one"));
        } else {
            assert_eq!(primary, fixture!("absent-zero"));
        }
        assert_eq!(request(fixture!("queue"))?, fixture!("immediate"));
        for body in [
            fixture!("outfits-request"),
            fixture!("loading-zombies-request"),
            fixture!("loading-radio-request"),
            fixture!("loading-map-request"),
        ] {
            let resource = protocol::loading::Resource::decode(body)?;
            assert_eq!(
                request(body)?,
                world.content.resources.replies(resource).concat()
            );
        }
        assert!(request(fixture!("regions-full"))?.is_empty());
        assert_eq!(request(fixture!("zip-one"))?, fixture!("zip-current"));
        if !returning {
            let created = request(fixture!("create-player"))?;
            assert_eq!(&created[..4], &fixture!("created-header")[..4]);
            saved = created[4..].to_vec();
            assert!(!saved.is_empty());
        }
        assert_eq!(
            request(fixture!("queue-done"))?,
            fixture!("queue-done-reply")
        );
    }
    let count: i64 = db.query_row("SELECT COUNT(*) FROM characters", [], |row| row.get(0))?;
    assert_eq!(count, 1);
    Ok(())
}
