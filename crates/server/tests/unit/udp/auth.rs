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
        id: world::simulation::SessionId(1),
        guid: session.client().unwrap(),
        handshake_bytes: 64 * 1024,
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

/// A game status probe consumes no account slot and cannot transition to an account lookup.
///
/// # Errors
///
/// Propagates valid transport encoding and decoding failures.
///
/// # Panics
///
/// Fails on an incorrect connection count, admission, repeated echo or reliable reply.
#[test]
fn game_status_probe() -> anyhow::Result<()> {
    use crate::{
        settings::Settings,
        udp::{Listener, game::Game},
    };
    let mut settings = Settings::default();
    settings.auth.max_players = 12;
    let (gate, jobs) = Gate::new(settings.auth);
    let mut server = Listener::new(settings, Vec::new(), gate, Game::channel(12).0);
    let source = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 30000);
    let mut confirmed = peer();
    // The handshake fixture has already advanced its transport by 40 ms.
    // The socket listener uses a separate origin to derive elapsed time.
    confirmed.started -= Duration::from_millis(40);
    server.peers.insert(source, confirmed);
    server
        .peers
        .insert(SocketAddrV4::new(Ipv4Addr::LOCALHOST, 30001), peer());
    let packet = |sequence, body: &[u8]| {
        Datagram::Data {
            flag: DataFlag::Flag84,
            sequence: DatagramId(sequence),
            records: vec![Record {
                delivery: Delivery::Unreliable,
                fragment: None,
                body,
            }],
        }
        .encode()
    };
    let ping = b"\x86\0\x74\0\x05local";
    let mut count = 0;
    for reply in server.receive(source, &packet(2, ping)?) {
        if let Datagram::Data { records, .. } = Datagram::decode(&reply)? {
            for record in records {
                if record.body.starts_with(&[0x86]) {
                    assert_eq!(record.delivery, Delivery::Unreliable);
                    assert_eq!(record.body, b"\x86\0\x74\0\x05local\0\0\0\x02\0\0\0\x0c");
                    count += 1;
                }
            }
        }
    }
    assert_eq!(count, 1);
    for request in [packet(3, ping)?, packet(4, &sample())?] {
        for reply in server.receive(source, &request) {
            if let Datagram::Data { records, .. } = Datagram::decode(&reply)? {
                assert!(records.iter().all(|r| r.body.first() != Some(&0x86)));
            }
        }
    }
    assert!(matches!(server.peers[&source].admission, Admission::Probed));
    assert!(jobs.is_empty());
    let probe = server.peers.get_mut(&source).unwrap();
    probe.login_deadline = Instant::now();
    probe.poll_login()?;
    assert_eq!(probe.session.phase(), Phase::Closing);
    Ok(())
}

/// Invalid probe input must not consume the peer's admission transition.
///
/// # Panics
///
/// Fails on acceptance of malformed, trailing or oversized labels.
#[test]
fn game_status_probe_bounds() {
    let mut probe = peer();
    for body in [
        b"\x86\0\x74\0\0".as_slice(),
        b"\x86\0\x74\0\x02a",
        b"\x86\0\x74\0\x01ab",
        b"\x86\0\x74\0\x01\n",
        &[0x86; 261],
    ] {
        assert!(probe.answer_probe(body, 1, 16).is_err());
        assert!(matches!(probe.admission, Admission::Waiting));
    }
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

/// Admission diagnostics identify the session without disclosing credentials or ban text.
///
/// # Panics
///
/// Fails on an unexpected admission phase, missing fields, leaked text or a broken log pipe.
#[test]
fn admission_diagnostics() {
    use std::io::Read;
    // Other tests can reach the same login callsites first on threads with no
    // subscriber. Keep both dispatches registered so tracing resolves interest
    // per thread instead of caching that thread's disabled state for all peers.
    let _silent = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::new());
    let (mut reader, writer) = std::io::pipe().unwrap();
    let subscriber = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_max_level(tracing::Level::DEBUG)
        .with_writer(std::sync::Mutex::new(writer))
        .finish();
    let bytes = sample();
    tracing::subscriber::with_default(subscriber, || {
        let _span = tracing::info_span!("session", client_id = 17).entered();
        let mut current = peer();
        assert_eq!(current.progress(), "handshake");
        current.confirmation_rtt = Some(Duration::from_millis(40));
        assert_eq!(current.progress(), "login");
        let (mut gate, mut jobs) = Gate::new(Auth::default());
        current.admission = gate
            .start(&current, Ipv4Addr::LOCALHOST, &bytes, std::iter::empty())
            .unwrap();
        assert_eq!(current.progress(), "account_check");
        login_job(&mut jobs)
            .reply
            .send(Ok(Grant {
                player: PlayerId(81),
                registered: true,
            }))
            .unwrap();
        current.poll_login().unwrap();
        assert_eq!(current.progress(), "world_details");
        let mut refused = peer();
        refused
            .deny(Reject::BannedReason("private moderation context".into()))
            .unwrap();
        assert_eq!(refused.progress(), "login_refused");
    });
    let mut log = String::new();
    reader.read_to_string(&mut log).unwrap();
    for field in [
        "client_id=17",
        "player authenticated",
        "player_id=81",
        "registered=true",
        "slot=0",
        "elapsed_ms=",
        "rtt_ms=40",
        "login refused",
        "reason=Banned",
    ] {
        assert!(log.contains(field), "missing {field}");
    }
    assert!(!log.contains("private moderation context"));
    assert!(!log.contains(std::str::from_utf8(&bytes[13..73]).unwrap()));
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

/// Admits a primary survivor through `listener` and returns the pending ConnectedPlayer ACK.
///
/// The synthetic peer at `address` acknowledges all other data before returning.
///
/// # Errors
///
/// Propagates world setup, simulation, transport and timer failures.
///
/// # Panics
///
/// Fails if the clock echo changes, a local reply or initial lighting is
/// missing or duplicated, or a datagram uses the wrong delivery mode.
async fn pending_visit(
    listener: &mut crate::udp::Listener,
    address: SocketAddrV4,
) -> anyhow::Result<Vec<u8>> {
    use crate::{bootstrap, udp::entry::Context};
    use protocol::raknet::{Ack, SystemIndex};

    let world = bootstrap::prepare(
        &listener.settings,
        &Connection::open_in_memory()?,
        crate::test_registry::registry(),
    )?;
    let mut current = peer();
    // The transport fixture has already sampled a 40 ms ACK.
    current.started -= Duration::from_millis(40);
    let mut transfer = Transfer::new(Slot(0));
    let context = Context {
        game: &listener.game,
        gate: &listener.gate,
        content: &world.content,
        player: PlayerId(81),
        session: current.id,
        slot: transfer.slot,
        username: "Tester",
        ip: *address.ip(),
    };
    let position = [10770.5, 10271.5, 0.0];
    let mut out = Vec::new();
    let entry = &mut transfer.join.entry;
    // The client's cached TimeSync retains the server reading across a resample.
    let mut resample = *fixture!("connect-time");
    for reading in [41_i64, 42] {
        resample[3..11].copy_from_slice(&reading.to_be_bytes());
        entry.receive(
            &resample,
            &context,
            position,
            &mut current.session,
            &mut out,
        )?;
        let Datagram::Data { records, .. } = Datagram::decode(out.last().unwrap())? else {
            panic!("expected a clock sample");
        };
        assert_eq!(&records[0].body[..11], &resample[..11]);
        resample[11..].copy_from_slice(&records[0].body[11..]);
    }
    let clock_replies = out.len();
    entry.receive(
        fixture!("connect-request"),
        &context,
        position,
        &mut current.session,
        &mut out,
    )?;
    tokio::time::timeout(Duration::from_secs(2), async {
        while out.len() == clock_replies {
            entry.poll(
                &context,
                position,
                Some(0.0),
                &mut current.session,
                &mut out,
            )?;
            if out.len() == clock_replies {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        }
        Ok::<_, SessionError>(())
    })
    .await??;
    current.admission = Admission::Authorized {
        username: context.username.to_owned(),
        key: context.username.to_lowercase(),
        player: context.player,
        transfer,
    };
    listener.clients.insert(current.guid, SystemIndex(0));
    listener.peers.insert(address, current);
    let mut withheld = None;
    let mut lighting = 0;
    let mut weather = 0;
    for wire in out {
        let Datagram::Data {
            sequence, records, ..
        } = Datagram::decode(&wire)?
        else {
            panic!("expected reliable admission data")
        };
        let ack = Datagram::Ack(Ack {
            first: sequence,
            last: sequence,
        })
        .encode()?;
        for record in &records {
            if record.body.starts_with(&[0x86, 0, 188]) {
                assert!(withheld.is_none());
                assert!(matches!(record.delivery, Delivery::Reliable(_)));
                assert_eq!(record.body.len(), 51);
                weather += 1;
            }
            if record.body.starts_with(&[0x86, 0, 191, 0]) {
                assert!(withheld.is_some(), "lighting must follow the local player");
                assert!(matches!(record.delivery, Delivery::Reliable(_)));
                assert_eq!(record.body.len(), 152);
                let ambient = f32::from_be_bytes(record.body[40..44].try_into()?);
                assert!(ambient > 0.7, "the initial morning must be lit");
                lighting += 1;
            }
        }
        if records.iter().any(|r| r.body.starts_with(&[0x86, 0, 7])) {
            assert!(withheld.replace(ack).is_none());
        } else {
            listener.receive(address, &ack);
        }
    }
    assert_eq!(weather, 1, "expected one initial weather snapshot");
    assert_eq!(lighting, 1, "expected one initial climate snapshot");
    Ok(withheld.expect("no ConnectedPlayer reply"))
}

/// Counts a world visit only on its own first ACK and releases cancelled reservations.
///
/// # Errors
///
/// Propagates admission, queue and simulation shutdown errors.
///
/// # Panics
///
/// Fails on an early, late, duplicate or misattributed visit, a lost session,
/// or leaked queue capacity after the player disconnects.
#[tokio::test]
async fn world_visit_receipt() -> anyhow::Result<()> {
    use crate::{
        settings::Settings,
        udp::{Listener, game::Game},
    };

    let address = SocketAddrV4::new(Ipv4Addr::new(192, 0, 2, 2), 30000);
    for confirmed in [false, true] {
        let mut settings = Settings::default();
        settings.auth.max_players = 1;
        let (gate, mut jobs) = Gate::new(settings.auth);
        let (game, owner) = Game::channel(1);
        let task = tokio::spawn(owner.run(gate.writer(), 1));
        let mut listener = Listener::new(settings, Vec::new(), gate, game);
        let ack = pending_visit(&mut listener, address).await?;
        assert!(jobs.is_empty());
        assert!(matches!(
            listener.gate.reserve_visit(),
            Err(SessionError::Limit)
        ));
        if confirmed {
            listener.receive(address, &ack);
            let Work::Visit { player, ip } = jobs.try_recv()? else {
                panic!("expected one confirmed visit")
            };
            assert_eq!(player, PlayerId(81));
            assert_eq!(ip, *address.ip());
            listener.receive(address, &ack);
            assert!(listener.peers.contains_key(&address));
        }
        assert_eq!(listener.online, usize::from(confirmed));
        // A dropped peer releases both the unconsumed visit permit and world membership.
        drop(
            listener
                .remove(address, "test disconnect")
                .expect("missing world entry"),
        );
        listener.receive(address, &ack);
        assert_eq!(listener.online, 0);
        assert!(jobs.is_empty());
        drop(listener.gate.reserve_visit()?);
        drop(listener);
        tokio::time::timeout(Duration::from_secs(2), task).await???;
    }
    Ok(())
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
        max_players: 16,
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

/// A full world may submit one account check or profile read per reserved slot.
///
/// The worker deliberately remains idle during each burst. This exercises the
/// channel bound independently of machine speed and SQLite performance.
///
/// # Panics
///
/// Fails on a lost reservation, duplicate slot, early denial or missing profile.
#[test]
fn full_world_admission_bursts() {
    let policy = Auth {
        max_players: 128,
        attempts_per_minute: 256,
        ..Auth::default()
    };
    let (mut gate, mut jobs) = Gate::new(policy);
    let mut peers = Vec::new();
    let ip = Ipv4Addr::LOCALHOST;
    for number in 0..128u8 {
        let mut current = peer();
        let mut body = sample();
        body[5..11].copy_from_slice(format!("qa{number:04}").as_bytes());
        current.admission = gate.start(&current, ip, &body, peers.iter()).unwrap();
        assert!(
            matches!(current.admission, Admission::Checking { slot, .. } if slot == Slot(number))
        );
        peers.push(current);
    }
    assert_eq!(
        gate.start(&peer(), ip, &sample(), peers.iter()).err(),
        Some(Reject::ServerFull)
    );
    for (number, current) in peers.iter_mut().enumerate() {
        let player = PlayerId(i64::try_from(number).unwrap() + 1);
        login_job(&mut jobs)
            .reply
            .send(Ok(Grant {
                player,
                registered: true,
            }))
            .unwrap();
        assert!(current.poll_login().unwrap().is_empty());
        assert_eq!(current.player(), Some(player));
    }
    let mut waiting = Vec::new();
    for current in &peers {
        let (result, receiver) = oneshot::channel();
        gate.profile(crate::profiles::Job {
            player: current.player().unwrap(),
            reset_id: 1,
            create: None,
            result,
        })
        .unwrap();
        waiting.push(receiver);
    }
    assert_eq!(jobs.len(), peers.len());
    for current in &peers {
        let Work::Profile(job) = jobs.try_recv().unwrap() else {
            panic!()
        };
        assert_eq!(Some(job.player), current.player());
        assert!(!job.result.is_closed());
    }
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

/// Drives the complete catalog through the bounded reliable sender for a nonzero slot.
///
/// # Errors
///
/// Propagates world initialization, transport and decoding failures.
///
/// # Panics
///
/// Fails on premature profile access, missing regions, lost credit, reordered
/// parts, changes to the common dictionary or duplicate delivery after completion.
#[test]
fn catalog_delivery_with_ack_credit() -> anyhow::Result<()> {
    let db = Connection::open_in_memory()?;
    let world = crate::bootstrap::prepare(
        &crate::settings::Settings::default(),
        &db,
        crate::test_registry::registry(),
    )?
    .setup;
    let mut session = peer().session;
    let slot = Slot(1);
    let mut transfer = Transfer::new(slot);
    let mut part = 0;
    let mut body = Vec::new();
    let mut pending = Vec::new();
    for _ in 0..world.regions.len() {
        let mut out = Vec::new();
        transfer.poll(&world, &mut session, &mut out)?;
        assert!(!out.is_empty());
        for packet in out {
            let Datagram::Data { sequence, .. } = Datagram::decode(&packet)? else {
                panic!()
            };
            pending.push(sequence);
        }
    }
    let mut out = Vec::new();
    let mut stalls = 0;
    for _ in 0..=world.details.count() * 2 {
        transfer.poll(&world, &mut session, &mut out)?;
        if out.is_empty() {
            assert!(!pending.is_empty());
            stalls += 1;
            for sequence in pending.drain(..) {
                let ack = Datagram::Ack(protocol::raknet::Ack {
                    first: sequence,
                    last: sequence,
                })
                .encode()?;
                session.receive(&ack, [0; 8])?;
            }
            continue;
        }
        assert!(stalls > 0);
        for packet in out.drain(..) {
            let Datagram::Data {
                sequence, records, ..
            } = Datagram::decode(&packet)?
            else {
                panic!()
            };
            pending.push(sequence);
            for record in records {
                assert!(record.fragment.is_none());
                assert_eq!(record.body, world.details.part(part, slot)?);
                assert_eq!(
                    usize::try_from(u32::from_be_bytes(record.body[9..13].try_into()?))?,
                    body.len()
                );
                body.extend_from_slice(&record.body[17..]);
                part += 1;
            }
        }
        if part == world.details.count() {
            break;
        }
        assert!(transfer.receive(fixture!("profile-zero")).is_err());
    }
    assert!(stalls >= 3);
    assert!(part > 48);
    assert_eq!(part, world.details.count());
    assert_eq!(body[6], slot.0);
    assert!(body.ends_with(world.details.dictionary_bytes()));
    transfer.receive(fixture!("details-client"))?;
    transfer.receive(fixture!("profile-zero"))?;
    transfer.poll(&world, &mut session, &mut out)?;
    assert!(out.is_empty());
    Ok(())
}

/// Only a terminal empty response opens the queue, for both captured rosters.
///
/// The returning roster keeps the captured profile envelope fields but
/// replaces the scrubbed character with a valid save from this test world.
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
    use crate::{bootstrap, profiles::Answer, settings::Settings, udp::join::Join};
    use protocol::{character, create::CreatePlayer, profile::Reply};

    let content = bootstrap::prepare(
        &Settings::default(),
        &Connection::open_in_memory()?,
        crate::test_registry::registry(),
    )?
    .content;
    let Reply::Present { position, name, .. } = Reply::decode(fixture!("present-zero"))? else {
        anyhow::bail!("expected a returning survivor");
    };
    let request = CreatePlayer::decode(fixture!("create-player"))?;
    let saved = character::initial(&request, position, &content.definitions)?;
    let returning = Reply::Present {
        position,
        name,
        character: &saved,
    }
    .encode()?;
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
            returning.clone()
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

/// A valid profile envelope cannot authorize a scrubbed character save.
///
/// # Errors
///
/// Propagates world setup, request and storage queue failures.
///
/// # Panics
///
/// Fails if the session returns the inert fixture to a client, advances to
/// the queue or reports a different failure from the appearance check.
#[test]
fn reject_scrubbed_character_before_delivery() -> anyhow::Result<()> {
    use crate::{bootstrap, profiles::Answer, settings::Settings, udp::join::Join};

    let content = bootstrap::prepare(
        &Settings::default(),
        &Connection::open_in_memory()?,
        crate::test_registry::registry(),
    )?
    .content;
    let (gate, mut jobs) = Gate::new(Auth::default());
    let mut session = peer().session;
    let mut join = Join::default();
    let mut out = Vec::new();
    let player = PlayerId(3);
    join.receive(fixture!("profile-zero"))?;
    join.poll(&gate, player, &content, &mut session, &mut out)?;
    let Work::Profile(job) = jobs.try_recv()? else {
        anyhow::bail!("expected a lookup for slot zero");
    };
    let answer = Answer::Profile {
        packet: fixture!("present-zero").to_vec(),
        present: true,
    };
    assert!(job.result.send(answer).is_ok());
    assert!(matches!(
        join.poll(&gate, player, &content, &mut session, &mut out),
        Err(SessionError::Mismatch)
    ));
    assert!(out.is_empty());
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
        let world =
            bootstrap::prepare(&Settings::default(), &db, crate::test_registry::registry())?;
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

/// Checks the detached listener sends a reliable save notice only after a healthy worker result.
///
/// # Errors
///
/// Propagates setup, loopback UDP, checkpoint, transport and timer failures.
///
/// # Panics
///
/// Fails if the tick cannot drain, a failed save reports success or the notice bypasses its ACK.
#[tokio::test]
async fn graceful_shutdown_notice() -> anyhow::Result<()> {
    use crate::{
        settings::Settings,
        udp::{Listener, game::Game, shutdown::Closing},
    };
    use protocol::raknet::{Ack, Control};
    use tokio::{net::UdpSocket, time::timeout};
    for saved in [true, false] {
        let local = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 0);
        let client = UdpSocket::bind(local).await?;
        let socket = UdpSocket::bind(local).await?;
        let std::net::SocketAddr::V4(address) = client.local_addr()? else {
            anyhow::bail!("expected IPv4")
        };
        let settings = Settings::default();
        let (gate, mut jobs) = Gate::new(settings.auth);
        let (game, owner) = Game::channel(1);
        let tick = tokio::spawn(owner.run(gate.writer(), 1));
        let mut listener = Listener::new(settings, Vec::new(), gate, game);
        let ack = pending_visit(&mut listener, address).await?;
        listener.receive(address, &ack);
        assert!(matches!(jobs.try_recv()?, Work::Visit { .. }));
        let closing = Closing::detach(&mut listener, socket);
        assert!(listener.peers.is_empty() && listener.online == 0);
        drop(listener);
        timeout(Duration::from_secs(2), tick).await???;
        let mut input = [0u8; 2048];
        assert_eq!(
            client.try_recv(&mut input).unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        let finish = tokio::spawn(closing.finish(saved));
        if saved {
            let (n, sender) =
                timeout(Duration::from_secs(1), client.recv_from(&mut input)).await??;
            let Datagram::Data {
                sequence, records, ..
            } = Datagram::decode(&input[..n])?
            else {
                anyhow::bail!("expected shutdown notice")
            };
            assert_eq!(records.len(), 1);
            assert!(matches!(records[0].delivery, Delivery::Reliable(_)));
            assert_eq!(records[0].body, &[0x86, 0, 108]);
            let receipt = Datagram::Ack(Ack {
                first: sequence,
                last: sequence,
            })
            .encode()?;
            client.send_to(&receipt, sender).await?;
        }
        let (n, _) = timeout(Duration::from_secs(1), client.recv_from(&mut input)).await??;
        let Datagram::Data { records, .. } = Datagram::decode(&input[..n])? else {
            anyhow::bail!("expected closing transport")
        };
        assert_eq!(records[0].body, Control::Disconnect.encode());
        timeout(Duration::from_secs(1), finish).await???;
    }
    Ok(())
}

/// Verifies one missed character write remains visible after a later successful checkpoint.
///
/// # Errors
///
/// Propagates database or bounded worker queue setup failures.
///
/// # Panics
///
/// Fails when a partial checkpoint is reported as a successful shutdown.
#[test]
fn shutdown_checkpoint_failure() -> anyhow::Result<()> {
    for missing in [true, false] {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE world_state(id INTEGER PRIMARY KEY);INSERT INTO world_state VALUES(1);
            CREATE TABLE players(id INTEGER PRIMARY KEY,username TEXT NOT NULL);",
        )?;
        crate::profiles::initialize(&db)?;
        crate::udp::calendar::Calendar::load(&db, 17)?;
        let (tx, rx) = mpsc::channel(2);
        for seconds in 1..=2 {
            let mut positions = HashMap::new();
            if missing && seconds == 1 {
                positions.insert(PlayerId(5), [15., 25., 0.]);
            }
            tx.try_send(Work::Positions {
                reset_id: 17,
                elapsed: Duration::from_secs(seconds),
                positions,
                survival: HashMap::new(),
                sedan: None,
            })
            .map_err(|_| anyhow::anyhow!("could not queue checkpoint"))?;
        }
        drop(tx);
        assert_eq!(
            work(
                db,
                Auth::default(),
                rx,
                &protocol::character::Definitions::default()
            ),
            !missing
        );
    }
    Ok(())
}
