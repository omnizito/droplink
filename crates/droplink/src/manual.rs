//! Unauthenticated public discovery by IPv4 for networks which filter multicast.
use anyhow::{ensure, Result};
use std::{
    net::{Ipv4Addr, SocketAddrV4},
    time::Duration,
};
use tokio::net::UdpSocket;
const PORT: u16 = 45321;
const PREFIX: &[u8] = b"DROPLINK-IP1";
const QUERY_SIZE: usize = 1024;
pub async fn advertise(identity: &crate::net::Identity, quic_port: u16) -> Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, PORT)).await?;
    let mut response = Vec::from(PREFIX);
    response.extend_from_slice(&[0; 16]);
    response.extend_from_slice(&quic_port.to_be_bytes());
    response.extend_from_slice(&identity.cert);
    ensure!(
        response.len() <= QUERY_SIZE,
        "Discovery certificate too long"
    );
    tokio::spawn(async move {
        let mut buf = [0u8; QUERY_SIZE + 1];
        while let Ok((n, peer)) = socket.recv_from(&mut buf).await {
            if n == QUERY_SIZE && buf.starts_with(PREFIX) {
                response[PREFIX.len()..PREFIX.len() + 16]
                    .copy_from_slice(&buf[PREFIX.len()..PREFIX.len() + 16]);
                let _ = socket.send_to(&response, peer).await;
            }
        }
    });
    Ok(())
}
pub async fn resolve(ip: Ipv4Addr) -> Result<String> {
    ensure!(
        !ip.is_multicast() && !ip.is_broadcast() && !ip.is_unspecified(),
        "Enter one device address"
    );
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).await?;
    socket.connect((ip, PORT)).await?;
    let mut query = [0u8; QUERY_SIZE];
    query[..PREFIX.len()].copy_from_slice(PREFIX);
    let end = PREFIX.len() + 16;
    query[PREFIX.len()..end].copy_from_slice(uuid::Uuid::new_v4().as_bytes());
    let mut reply = [0u8; QUERY_SIZE + 1];
    for _ in 0..3 {
        socket.send(&query).await?;
        if let Ok(Ok(n)) =
            tokio::time::timeout(Duration::from_secs(1), socket.recv(&mut reply)).await
        {
            if n > end + 2 && n <= QUERY_SIZE && reply[..end] == query[..end] {
                let port = u16::from_be_bytes([reply[end], reply[end + 1]]);
                use base64::Engine;
                let cert =
                    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&reply[end + 2..n]);
                return Ok(format!("droplink:1/{}/{cert}", SocketAddrV4::new(ip, port)));
            }
        }
    }
    anyhow::bail!("No DropLink receiver answered at {ip}")
}
