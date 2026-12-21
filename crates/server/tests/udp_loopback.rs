//! Local UDP smoke test for the no-Steam capture environment.
//!
//! Uses the synthetic probe from `Start-PzCapture.ps1` on ephemeral ports.
//! No game process, capture driver or protocol assumptions are required.

use std::net::Ipv4Addr;
use std::time::Duration;

use bytes::Bytes;
use tokio::net::UdpSocket;
use tokio::time::timeout;

/// Checks that a loopback datagram reaches the receiver intact with its source address.
///
/// Returns `Ok(())` after the receiver verifies the sender and the complete payload.
///
/// # Errors
///
/// Returns an error if a socket operation fails or no datagram arrives within two seconds.
///
/// # Panics
///
/// Fails if the sender reports a partial write or the source or payload differs.
#[tokio::test]
async fn receives_local_udp_probe() -> anyhow::Result<()> {
    let receiver = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let probe = Bytes::from_static(b"Ruzoid loopback check");
    let sent = sender.send_to(&probe, receiver.local_addr()?).await?;
    assert_eq!(sent, probe.len());

    let mut buffer = [0; 64];
    let (size, source) = timeout(Duration::from_secs(2), receiver.recv_from(&mut buffer)).await??;
    assert_eq!(source, sender.local_addr()?);
    assert_eq!(&buffer[..size], probe.as_ref());
    Ok(())
}
