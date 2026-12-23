//! Private support storage, session isolation and bounded transport queues.
use super::*;
use crate::{
    settings::Auth,
    udp::{auth, game::Game},
};
use protocol::{
    raknet::{
        Channel, DataFlag, Datagram, DatagramId, Delivery, Order, OrderIndex, Record,
        ReliableIndex, ServerGuid,
    },
    social::{self, Ticket, TicketId},
};
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    path::Path,
};
use world::simulation::{Player, SessionId};

/// Borrows the sanitized protocol fixture named by a literal stem.
macro_rules! fixture {
    ($stem:literal) => {
        include_bytes!(concat!(
            "../../../../protocol/tests/fixtures/",
            $stem,
            ".bin"
        ))
        .as_slice()
    };
}

/// Creates two independent accounts in an isolated migrated database.
///
/// # Errors
///
/// Propagates schema or insertion failures.
fn database() -> anyhow::Result<Connection> {
    let db = accounts::open(Path::new(":memory:"))?;
    db.execute_batch(
        "INSERT INTO players(id, username, username_key, password_phc)
         VALUES (1,'Reader','reader','disabled'),(2,'Other','other','disabled');",
    )?;
    Ok(db)
}

/// Returns a simulated acknowledged entry for `player`.
///
/// # Errors
///
/// Propagates queue admission errors.
fn confirmed(player: PlayerId) -> anyhow::Result<Entry> {
    let (game, _owner) = Game::channel(1);
    let membership = game.enter(
        player,
        Player {
            session: SessionId(1),
            position: [10.5, 11.5, 0.0],
            width: 13,
        },
    )?;
    Ok(Entry::InWorld {
        membership,
        visit: None,
    })
}

/// Establishes a transport from the sanitized handshake without opening sockets.
///
/// # Errors
///
/// Propagates endpoint parsing, encoding and admission failures.
fn transport() -> anyhow::Result<Session> {
    let mut session = Session::new(
        ServerGuid([1; 8]),
        "192.0.2.1:16261".parse()?,
        "192.0.2.2:30000".parse()?,
        [SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0); 10],
    );
    for packet in [
        fixture!("request1"),
        fixture!("request2"),
        fixture!("request"),
    ] {
        session.receive(packet, *b"srv-time")?;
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
    .encode()?;
    session.receive(&incoming, *b"srv-time")?;
    session.receive_at(fixture!("ack"), Duration::from_millis(40))?;
    Ok(session)
}

/// Checks empty, new and repeated submissions against the captured replies.
///
/// # Errors
///
/// Propagates storage, encoding or lookup errors.
///
/// # Panics
///
/// Fails on duplicate tickets, data disclosure or mismatched reply bytes.
#[test]
fn own_list_and_idempotent_creation() -> anyhow::Result<()> {
    let mut db = database()?;
    let owner = PlayerId(1);
    let other = PlayerId(2);
    assert_eq!(
        accounts::ticket_list(&mut db, owner, &[])?,
        fixture!("social-ticket-empty")
    );
    for _ in 0..3 {
        assert_eq!(
            accounts::ticket_list(&mut db, owner, &["mmm".into()])?,
            fixture!("social-ticket-list")
        );
    }
    assert_eq!(
        accounts::ticket_list(&mut db, other, &[])?,
        fixture!("social-ticket-empty")
    );
    let expected = social::tickets(&[Ticket {
        id: TicketId(2),
        author: "Other",
        text: "mmm",
        viewed: false,
    }])?;
    assert_eq!(
        accounts::ticket_list(&mut db, other, &["mmm".into()])?,
        expected
    );
    db.execute("UPDATE support_tickets SET viewed=1 WHERE player_id=2", [])?;
    let mut viewed = expected;
    let flag = viewed.len() - 2;
    viewed[flag] = 1;
    assert_eq!(accounts::ticket_list(&mut db, other, &[])?, viewed);
    assert_eq!(
        accounts::ticket_list(&mut db, owner, &[])?,
        fixture!("social-ticket-list")
    );
    Ok(())
}

/// Rejects invalid batches atomically and bounds the largest stored response.
///
/// # Errors
///
/// Propagates database operations outside deliberate rejection checks.
///
/// # Panics
///
/// Fails on a partial batch, an invalid account, a quota breach or a malformed row.
#[test]
fn size_limits_and_rollback() -> anyhow::Result<()> {
    let mut db = database()?;
    let owner = PlayerId(1);
    assert!(accounts::ticket_list(&mut db, PlayerId(999), &["new".into()]).is_err());
    for bad in ["\n".into(), " ".into(), "é".repeat(1025)] {
        assert!(accounts::ticket_list(&mut db, owner, &["valid".into(), bad]).is_err());
    }
    assert_eq!(
        accounts::ticket_list(&mut db, owner, &[])?,
        fixture!("social-ticket-empty")
    );
    db.execute(
        "UPDATE players SET username=?1 WHERE id=1",
        ["🦀".repeat(64)],
    )?;
    for index in 0..10 {
        let message = format!("{index}{}", "x".repeat(2047));
        accounts::ticket_list(&mut db, owner, &[message])?;
    }
    let full = accounts::ticket_list(&mut db, owner, &[])?;
    assert_eq!(full.len(), 7 + 10 * (256 + 2048 + 10));
    assert_eq!(
        accounts::ticket_list(&mut db, owner, &["extra".into()])?,
        full
    );
    db.execute_batch(
        "PRAGMA ignore_check_constraints=ON;
                      UPDATE support_tickets SET message=printf('%3000s','x') WHERE id=1;",
    )?;
    assert!(accounts::ticket_list(&mut db, owner, &[]).is_err());
    Ok(())
}

/// Exercises the real worker and prevents a forged author or filter from changing ownership.
///
/// # Errors
///
/// Propagates storage, synthetic session and worker channel failures.
///
/// # Panics
///
/// Fails on unconfirmed access, incorrect routing or non-reliable delivery.
#[test]
fn authenticated_worker_and_private_delivery() -> anyhow::Result<()> {
    let mut db = database()?;
    accounts::ticket_list(&mut db, PlayerId(1), &["private".into()])?;
    let other = PlayerId(2);
    let entry = confirmed(other)?;
    let mut tickets = Tickets::default();
    let mut session = transport()?;
    let mut out = Vec::new();
    let (gate, jobs) = Gate::new(Auth::default());
    tickets.receive(&Entry::Ready, fixture!("social-ticket-create"))?;
    tickets.poll(&gate, other, &mut session, &mut out)?;
    assert!(jobs.is_empty());
    assert!(tickets.receive(&entry, &[0x86, 0, 255]).is_err());
    for body in [
        fixture!("social-ticket-all"),
        fixture!("social-ticket-own"),
        fixture!("social-ticket-create"),
        fixture!("social-ticket-create"),
    ] {
        tickets.receive(&entry, body)?;
    }
    tickets.poll(&gate, other, &mut session, &mut out)?;
    assert!(out.is_empty());
    assert_eq!(jobs.len(), 1);
    drop(gate);
    auth::work(
        db,
        Auth::default(),
        jobs,
        &protocol::character::Definitions::default(),
    );
    let (gate, jobs) = Gate::new(Auth::default());
    assert!(tickets.next.is_some());
    // Keep the cooldown deterministic even on a suspended test process.
    tickets.next = Some(Instant::now() + Duration::from_secs(60));
    tickets.receive(&entry, fixture!("social-ticket-own"))?;
    tickets.poll(&gate, other, &mut session, &mut out)?;
    assert!(jobs.is_empty());
    assert!(tickets.refresh);
    tickets.next = Some(Instant::now());
    tickets.poll(&gate, other, &mut session, &mut out)?;
    assert_eq!(jobs.len(), 1);
    assert_eq!(out.len(), 1);
    let Datagram::Data { records, .. } = Datagram::decode(&out[0])? else {
        panic!("expected reliable ticket list")
    };
    assert_eq!(records.len(), 1);
    assert!(matches!(records[0].delivery, Delivery::Reliable(_)));
    assert_eq!(
        records[0].body,
        social::tickets(&[Ticket {
            id: TicketId(2),
            author: "Other",
            text: "mmm",
            viewed: false,
        }])?
    );
    Ok(())
}

/// Verifies saturation retries and durability after the submitting session disappears.
///
/// # Errors
///
/// Propagates setup, queue and storage failures.
///
/// # Panics
///
/// Fails if retries lose a batch, exceed the buffer or discard an accepted write.
#[test]
fn saturated_queue_and_disconnect() -> anyhow::Result<()> {
    let mut db = database()?;
    let owner = PlayerId(1);
    let entry = confirmed(owner)?;
    let (gate, mut jobs) = Gate::new(Auth {
        max_players: 1,
        ..Auth::default()
    });
    let reserved = gate.reserve_visit()?;
    let mut tickets = Tickets::default();
    for letter in b'a'..=b'h' {
        let mut body = fixture!("social-ticket-create").to_owned();
        body[13] = letter;
        tickets.receive(&entry, &body)?;
    }
    tickets.submit(&gate, owner)?;
    assert!(tickets.refresh);
    assert_eq!(tickets.messages.len(), 4);
    drop(reserved);
    tickets.submit(&gate, owner)?;
    let Work::Tickets(job) = jobs.try_recv()? else {
        panic!("expected tickets")
    };
    assert_eq!(job.messages.len(), 4);
    drop(tickets);
    job.run(&mut db);
    let listed = accounts::ticket_list(&mut db, owner, &[])?;
    assert_eq!(&listed[3..7], &4_i32.to_be_bytes());
    Ok(())
}
