use crate::net::{fingerprint, Identity};
use anyhow::{Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use mdns_sd::{ServiceDaemon, ServiceEvent, ServiceInfo};
use serde::Serialize;
use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, SocketAddr},
};
pub const SERVICE: &str = "_droplink._udp.local.";
#[derive(Clone, Serialize, Debug)]
pub struct Peer {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub ticket: String,
    pub fingerprint: String,
}
pub fn addresses() -> Result<Vec<Ipv4Addr>> {
    Ok(if_addrs::get_if_addrs()?
        .into_iter()
        .filter_map(|i| match i.ip() {
            IpAddr::V4(v) if !v.is_loopback() => Some(v),
            _ => None,
        })
        .collect())
}
pub fn announce(identity: &Identity, name: &str, port: u16) -> Result<(ServiceDaemon, String)> {
    let daemon = ServiceDaemon::new()?;
    let id = uuid::Uuid::new_v4().simple().to_string();
    let mut props = HashMap::from([
        ("name".to_string(), name.chars().take(48).collect()),
        ("os".into(), std::env::consts::OS.into()),
    ]);
    for (i, part) in B64
        .encode(&identity.cert)
        .as_bytes()
        .chunks(200)
        .enumerate()
    {
        props.insert(format!("cert{i}"), std::str::from_utf8(part)?.into());
    }
    let service = ServiceInfo::new(SERVICE, &id, &format!("{id}.local."), "", port, props)?
        .enable_addr_auto();
    let full = service.get_fullname().to_string();
    daemon.register(service)?;
    Ok((daemon, full))
}
pub async fn browse(
    daemon: &ServiceDaemon,
    own: &str,
    mut emit: impl FnMut(String, Option<Peer>),
) -> Result<()> {
    let rx = daemon.browse(SERVICE)?;
    while let Ok(event) = rx.recv_async().await {
        match event {
            ServiceEvent::ServiceResolved(info) if info.fullname != own => {
                let Some(ip) = info.get_addresses_v4().into_iter().min() else {
                    continue;
                };
                let cert = (0..12)
                    .map_while(|i| info.get_property_val_str(&format!("cert{i}")))
                    .collect::<String>();
                let Ok(der) = B64.decode(&cert) else { continue };
                if der.is_empty() {
                    continue;
                }
                let id = info.fullname.clone();
                let peer = Peer {
                    id: id.clone(),
                    name: info
                        .get_property_val_str("name")
                        .unwrap_or("Nearby device")
                        .into(),
                    platform: info.get_property_val_str("os").unwrap_or("device").into(),
                    ticket: format!(
                        "droplink:1/{}/{cert}",
                        SocketAddr::new(ip.into(), info.port)
                    ),
                    fingerprint: fingerprint(&der),
                };
                emit(id, Some(peer))
            }
            ServiceEvent::ServiceRemoved(_, id) => emit(id, None),
            _ => {}
        }
    }
    Ok(())
}
pub fn local_addr(port: u16) -> Result<SocketAddr> {
    Ok(SocketAddr::new(
        (*addresses()?.first().context("No LAN IPv4 address")?).into(),
        port,
    ))
}
