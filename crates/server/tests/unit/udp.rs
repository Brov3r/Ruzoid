//! Connection routing, capacity and isolation with deterministic offline packets.
use super::*;
use protocol::raknet::{
    ClientGuid, Control, DataFlag, DatagramId, Delivery, Record, ReliableIndex,
};

/// Creates a listener with memory for two unfinished handshakes.
fn listener() -> Listener {
    let (gate, _) = Gate::new(crate::settings::Auth::default());
    let mut server = Listener::new(Settings::default(), Vec::new(), gate);
    server.pending_budget = 2;
    server
}

/// Returns a loopback source for `port`.
fn endpoint(port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::LOCALHOST, port)
}

/// Encodes the second request for `id` at `local`.
///
/// # Panics
///
/// Fails if the target cannot be encoded.
fn request(local: SocketAddrV4, id: u8) -> Vec<u8> {
    Datagram::Request2 {
        server: local,
        client: ClientGuid([id; 8]),
    }
    .encode()
    .unwrap()
}

/// Failed transport authentication must permit an immediate fresh attempt.
///
/// # Panics
///
/// Fails if a refusal holds the endpoint until the retry timeout.
#[test]
fn reconnect_after_bad_password() {
    let mut server = listener();
    server.secret = b"required".to_vec();
    let peer = endpoint(30000);
    let req = request(server.local, 1);
    server.receive(peer, &req);
    let body = Control::Request {
        client: ClientGuid([1; 8]),
        time: [0; 8],
    }
    .encode();
    let packet = Datagram::Data {
        flag: DataFlag::Flag84,
        sequence: DatagramId(0),
        records: vec![Record {
            delivery: Delivery::Reliable(ReliableIndex(0)),
            fragment: None,
            body: &body,
        }],
    }
    .encode()
    .unwrap();
    let out = server.receive(peer, &packet);
    assert_eq!(out[1][10], 0x18);
    assert_eq!(server.receive(peer, &req)[0][0], 8);
}

/// Pending peers count towards capacity and malformed input affects only its sender.
///
/// # Panics
///
/// Fails if a rejection claims a slot, a replay changes state or a peer cannot reconnect.
#[test]
fn routing() {
    let mut server = listener();
    let a = endpoint(30001);
    let b = endpoint(30002);
    let c = endpoint(30003);
    let mut probe = Datagram::Request1.encode().unwrap();
    probe[17] = 7;
    assert_eq!(server.receive(a, &probe)[0][0], 0x19);
    assert!(server.peers.is_empty());
    let first = request(server.local, 1);
    let second = request(server.local, 2);
    let third = request(server.local, 3);
    assert_eq!(server.receive(a, &first)[0][0], 8);
    assert_eq!(server.receive(a, &first)[0][0], 8);
    assert_eq!(server.receive(b, &first)[0][0], 0x12);
    assert_eq!(server.receive(b, &second)[0][0], 8);
    assert_eq!(server.receive(c, &third)[0][0], 0x14);
    assert!(server.receive(b, &[0x84]).is_empty());
    assert!(server.peers.contains_key(&a));
    assert_eq!(server.receive(c, &third)[0][0], 8);
    server.settings.banned_ips.insert(Ipv4Addr::LOCALHOST);
    assert_eq!(server.receive(b, &second)[0][0], 0x17);
}

/// A logged-in player never consumes the unauthenticated handshake budget.
///
/// # Panics
///
/// Fails if a legacy setting or player reservation blocks a new transport.
#[test]
fn game_capacity_is_independent() {
    let mut server = listener();
    server.settings.legacy_connections = Some(1);
    server.settings.auth.max_players = 1;
    server.pending_budget = 1;
    let a = endpoint(31001);
    let b = endpoint(31002);
    let first = request(server.local, 1);
    assert_eq!(server.receive(a, &first)[0][0], 8);
    server.peers.get_mut(&a).unwrap().admission = Admission::Authorized {
        key: "first".into(),
        player: crate::accounts::PlayerId(1),
        transfer: transfer::Transfer::new(protocol::world::Slot(0)),
    };
    let next = request(server.local, 2);
    assert_eq!(server.receive(b, &next)[0][0], 8);
    assert_eq!(server.peers.len(), 2);
}
