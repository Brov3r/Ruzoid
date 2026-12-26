//! Complete sanitized chat, faction, ticket and radio envelopes from runs M and N.

mod coverage;

use protocol::{
    connected::OnlineId,
    login::Error,
    social::{self, ChatId, Invitation, Kind, Request, Route, Tag, Ticket, TicketId, Wave},
};

/// Includes the sanitized fixture with the given literal filename stem.
macro_rules! sample {
    ($name:literal) => {
        include_bytes!(concat!("fixtures/social-", $name, ".bin")).as_slice()
    };
}

/// Resolves the channel `id` declared in N or returns `None` if it is unknown.
fn lookup(id: ChatId) -> Option<Kind> {
    match id.0 {
        0 => Some(Kind::General),
        1 => Some(Kind::Say),
        2 => Some(Kind::Shout),
        3 => Some(Kind::Radio),
        4 => Some(Kind::Admin),
        5 => Some(Kind::Server),
        6 => Some(Kind::Whisper),
        7 => Some(Kind::Faction),
        _ => None,
    }
}

/// Decodes `body` and checks every truncation and one oversized envelope.
///
/// # Errors
///
/// Propagates rejection of the complete fixture.
///
/// # Panics
///
/// Fails if a prefix or an extended body is accepted.
fn request(body: &[u8]) -> Result<Request<'_>, Error> {
    for end in 0..body.len() {
        assert!(Request::decode(&body[..end], lookup).is_err());
    }
    let mut extended = body.to_vec();
    extended.push(0);
    assert!(Request::decode(&extended, lookup).is_err());
    Request::decode(body, lookup)
}

/// Checks `actual` against `body` before recording the verified game ID.
///
/// # Panics
///
/// Fails on any difference from the sanitized server frame.
fn reply(actual: Vec<u8>, body: &[u8]) {
    assert_eq!(actual, body);
    coverage::record(body);
}

/// All eight observed memberships use their own type, tab, settings and optional names.
///
/// # Errors
///
/// Propagates a rejected channel join.
///
/// # Panics
///
/// Fails on a mismatch with N4122, N5504 or N35975.
#[test]
fn channel_memberships() -> Result<(), Error> {
    for (id, kind, expected) in [
        (0, Kind::General, sample!("join-general")),
        (1, Kind::Say, sample!("join-say")),
        (2, Kind::Shout, sample!("join-shout")),
        (3, Kind::Radio, sample!("join-radio")),
        (4, Kind::Admin, sample!("join-admin")),
        (
            5,
            Kind::Server,
            include_bytes!("fixtures/welcome-server.bin").as_slice(),
        ),
        (6, Kind::Whisper, sample!("join-whisper")),
        (7, Kind::Faction, sample!("join-faction")),
    ] {
        let names = (kind == Kind::Whisper).then_some(("Reader", "Neighbor"));
        reply(social::join(ChatId(id), kind, names)?, expected);
    }
    Ok(())
}

/// Channel type determines the text suffix in both directions.
///
/// # Errors
///
/// Propagates unexpected parsing or encoding failures.
///
/// # Panics
///
/// Fails on a wrong recipient, sender, ID, text or type-dependent extension.
#[test]
fn player_and_service_messages() -> Result<(), Error> {
    let start = sample!("whisper-start");
    assert!(
        request(start)?
            == Request::StartWhisper {
                author: "Reader",
                recipient: "Neighbor"
            }
    );
    coverage::record(start);
    for (body, id, kind, size) in [
        (sample!("say-send"), 1, Kind::Say, 8),
        (sample!("general-send"), 0, Kind::General, 8),
        (sample!("whisper-send"), 6, Kind::Whisper, 12),
    ] {
        let text = "m".repeat(size);
        assert!(
            request(body)?
                == Request::Chat {
                    id: ChatId(id),
                    kind,
                    author: "Reader",
                    text: &text,
                }
        );
        coverage::record(body);
    }
    for (body, id, kind, size) in [
        (sample!("general-receive"), 0, Kind::General, 8),
        (sample!("whisper-receive"), 6, Kind::Whisper, 12),
        (sample!("admin-receive"), 4, Kind::Admin, 25),
        (sample!("server-receive"), 5, Kind::Server, 16),
    ] {
        reply(
            social::message(ChatId(id), kind, "Reader", &"m".repeat(size))?,
            body,
        );
    }
    Ok(())
}

/// Client data cannot change the channel type, origin flags or body bounds.
///
/// # Panics
///
/// Fails if invalid lengths, strings, unsupported channels or missing members pass.
#[test]
fn channel_validation() {
    let general = sample!("general-send");
    assert!(Request::decode(general, |_| None).is_err());
    assert!(Request::decode(general, |_| Some(Kind::Say)).is_err());
    assert!(Request::decode(sample!("say-send"), |_| Some(Kind::Server)).is_err());
    let mut altered = general.to_vec();
    *altered.last_mut().unwrap() = 1;
    assert!(Request::decode(&altered, lookup).is_err());
    for (offset, value) in [(7, 255), (9, 255), (9, 0), (15, 8)] {
        let mut bad = general.to_vec();
        bad[offset] = value;
        assert!(Request::decode(&bad, lookup).is_err());
    }
    let mut long = general[..15].to_vec();
    long.extend(2049_i16.to_be_bytes());
    long.extend([b't'; 2049]);
    long.push(0);
    assert!(Request::decode(&long, lookup).is_err());
    assert!(social::join(ChatId(1), Kind::Whisper, None).is_err());
    assert!(social::join(ChatId(1), Kind::Say, Some(("A", "B"))).is_err());
    assert!(social::message(ChatId(-1), Kind::General, "A", "B").is_err());
    assert!(social::message(ChatId(1), Kind::Radio, "A", "B").is_err());
    assert!(social::message(ChatId(1), Kind::Say, "A", &"m".repeat(2049)).is_err());
}

/// The faction sequence distinguishes the owner, additional members and tag state.
///
/// # Errors
///
/// Propagates unexpected codec failures.
///
/// # Panics
///
/// Fails on reordered fields, missing flags or an unsupported negative acceptance.
#[test]
fn faction_membership() -> Result<(), Error> {
    let invitation = Invitation {
        title: "Union",
        host: "Neighbor",
        recipient: "Reader",
    };
    let tag = Tag {
        text: "GRN",
        color: 0xff00ff00,
    };
    for (body, expected) in [
        (
            sample!("faction-create"),
            Request::CreateFaction {
                title: "Union",
                owner: "Neighbor",
            },
        ),
        (
            sample!("faction-tag"),
            Request::ChangeTag {
                title: "Union",
                tag,
            },
        ),
        (sample!("faction-invite"), Request::Invite(invitation)),
        (sample!("faction-accept"), Request::Accept(invitation)),
    ] {
        assert!(request(body)? == expected);
        coverage::record(body);
    }
    reply(invitation.invite()?, sample!("faction-invite"));
    reply(invitation.accept()?, sample!("faction-accept"));
    reply(
        social::faction("Union", "Neighbor", &[], None)?,
        sample!("faction-initial"),
    );
    reply(
        social::faction("Union", "Neighbor", &[], Some(tag))?,
        sample!("faction-tagged"),
    );
    reply(
        social::faction("Union", "Neighbor", &["Reader"], Some(tag))?,
        sample!("faction-members"),
    );
    let mut refusal = sample!("faction-accept").to_vec();
    *refusal.last_mut().unwrap() = 0;
    assert!(Request::decode(&refusal, lookup).is_err());
    assert!(social::faction("Hi", "Neighbor", &[], None).is_err());
    let long = Tag {
        text: "ABCDX",
        ..tag
    };
    assert!(social::faction("Union", "Neighbor", &[], Some(long)).is_err());
    Ok(())
}

/// Support list filters and the create sentinel remain distinct from staff replies.
///
/// # Errors
///
/// Propagates unexpected codec failures.
///
/// # Panics
///
/// Fails on mismatched fields, an accepted reply or an invalid persistent ID.
#[test]
fn support_tickets() -> Result<(), Error> {
    for (body, expected) in [
        (sample!("ticket-all"), Request::ViewTickets { author: None }),
        (
            sample!("ticket-own"),
            Request::ViewTickets {
                author: Some("Reader"),
            },
        ),
        (
            sample!("ticket-create"),
            Request::AddTicket {
                author: "Reader",
                text: "mmm",
            },
        ),
    ] {
        assert!(request(body)? == expected);
        coverage::record(body);
    }
    let ticket = Ticket {
        id: TicketId(1),
        author: "Reader",
        text: "mmm",
        viewed: false,
    };
    reply(social::tickets(&[])?, sample!("ticket-empty"));
    reply(social::tickets(&[ticket])?, sample!("ticket-list"));
    let mut staff = sample!("ticket-create").to_vec();
    staff[16..].copy_from_slice(&1_i32.to_be_bytes());
    assert!(Request::decode(&staff, lookup).is_err());
    assert!(
        social::tickets(&[Ticket {
            id: TicketId(-1),
            ..ticket
        }])
        .is_err()
    );
    assert!(social::tickets(&[ticket; 2048]).is_err());
    Ok(())
}

/// Voice routes count integers and the recipient prefix carries the remote player ID.
///
/// # Errors
///
/// Propagates unexpected codec failures.
///
/// # Panics
///
/// Fails on truncated routes, unbounded fields or mismatched server identity.
#[test]
fn radio_routing_and_equipment() -> Result<(), Error> {
    let expected = [
        Route {
            frequency: 0,
            distance: 100,
            position: [10, 12],
        },
        Route {
            frequency: 90000,
            distance: 50,
            position: [12, 15],
        },
    ];
    for (body, delivered, count) in [
        (
            sample!("routes-empty-send"),
            sample!("routes-empty-receive"),
            0,
        ),
        (sample!("routes-one-send"), sample!("routes-one-receive"), 1),
        (sample!("routes-two-send"), sample!("routes-two-receive"), 2),
    ] {
        let Request::Radio(routing) = request(body)? else {
            panic!("expected a routing report");
        };
        assert_eq!(routing.is_empty(), count == 0);
        assert!(routing.routes().eq(expected[..count].iter().copied()));
        coverage::record(body);
        reply(routing.encode(OnlineId(4))?, delivered);
        assert!(routing.encode(OnlineId(-1)).is_err());
    }
    reply(social::equipped(OnlineId(4))?, sample!("equipped"));
    assert!(social::equipped(OnlineId(1024)).is_err());
    for (offset, value) in [
        (3, 1),
        (3, 2),
        (7, 3),
        (4, 255),
        (8, 255),
        (12, 255),
        (16, 1),
    ] {
        let mut bad = sample!("routes-one-send").to_vec();
        bad[offset] = value;
        assert!(Request::decode(&bad, lookup).is_err());
    }
    Ok(())
}

/// A proximity update uses the server's accepted square and the stock distance.
///
/// # Errors
///
/// Propagates rejection of an in-world position or online ID.
///
/// # Panics
///
/// Fails if the encoded route differs from N94 or permits invalid coordinates.
#[test]
fn proximity_from_authoritative_position() -> Result<(), Error> {
    let routing = social::Routing::proximity([10, 12])?;
    reply(routing.encode(OnlineId(4))?, sample!("routes-one-receive"));
    let edge = social::Routing::proximity([0, 65535])?;
    assert_eq!(edge.routes().next().unwrap().position, [0, 65535]);
    for outside in [[-1, 0], [0, -1], [65536, 0], [0, 65536]] {
        assert!(social::Routing::proximity(outside).is_err());
    }
    Ok(())
}

/// Radio and TV have independent subscription flags and optional content lengths.
///
/// # Errors
///
/// Propagates unexpected codec failures.
///
/// # Panics
///
/// Fails on changed presence flags, incorrect byte counts or invalid device values.
#[test]
fn broadcasts_and_world_devices() -> Result<(), Error> {
    for (body, packet, tv, channel, length, codes) in [
        (
            sample!("listen-radio"),
            sample!("wave-radio"),
            false,
            90000,
            110,
            "",
        ),
        (
            sample!("listen-tv"),
            sample!("wave-tv"),
            true,
            1200,
            35,
            "ccccc",
        ),
    ] {
        assert!(request(body)? == Request::Listen { channel, tv });
        coverage::record(body);
        let text = "m".repeat(length);
        let wave = Wave {
            source: [10, 12],
            channel,
            text: &text,
            codes,
            color: [0.25, 0.5, 1.0],
            strength: 10,
            tv,
        };
        reply(wave.encode()?, packet);
        assert!(
            Wave {
                color: [f32::NAN; 3],
                ..wave
            }
            .encode()
            .is_err()
        );
    }
    reply(social::power([10, 12, 0], 1, 0.75)?, sample!("power"));
    // Selector zero is source-derived. Only selector three has capture credit.
    for on in [false, true] {
        let expected = [&sample!("power")[..20], &[0, 0, u8::from(on)]].concat();
        assert_eq!(social::radio_switch([10, 12, 0], 1, on)?, expected);
    }
    assert!(social::radio_switch([10, 12, 32], 1, true).is_err());
    assert!(social::radio_switch([10, 12, 0], -1, false).is_err());
    assert!(social::power([10, 12, 0], 1, f32::NAN).is_err());
    assert!(social::power([10, 12, 0], -1, 0.5).is_err());
    let mut stop = sample!("listen-radio").to_vec();
    stop[7] = 0;
    assert!(Request::decode(&stop, lookup).is_err());
    Ok(())
}

/// Validates the yard client's faction creation fields after redaction.
///
/// # Errors
///
/// Propagates an unexpected packet decoding error.
///
/// # Panics
///
/// Fails on substituted identity, incomplete parameters or trailing bytes.
#[test]
fn yard_faction_request() -> Result<(), Error> {
    let body = sample!("faction-v1557");
    assert!(matches!(
        Request::decode(body, lookup)?,
        Request::CreateFaction {
            title: "Oak",
            owner: "ForestOwner"
        }
    ));
    coverage::record(body);
    for end in 0..body.len() {
        assert!(Request::decode(&body[..end], lookup).is_err());
    }
    assert!(Request::decode(&[body, &[0]].concat(), lookup).is_err());
    Ok(())
}
