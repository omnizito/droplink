use anyhow::{ensure, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine};
use quinn::{ClientConfig, Endpoint, ServerConfig, TransportConfig};
use rustls::{
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    RootCertStore,
};
use std::{net::SocketAddr, sync::Arc, time::Duration};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Identity {
    pub cert: Vec<u8>,
    pub(crate) key: Vec<u8>,
}
impl Identity {
    pub fn generate() -> Result<Self> {
        let c = rcgen::generate_simple_self_signed(vec!["droplink.local".into()])?;
        Ok(Self {
            cert: c.cert.der().to_vec(),
            key: c.key_pair.serialize_der(),
        })
    }
    pub fn listen(&self, addr: SocketAddr) -> Result<Endpoint> {
        let mut config = ServerConfig::with_single_cert(
            vec![CertificateDer::from(self.cert.clone())],
            PrivatePkcs8KeyDer::from(self.key.clone()).into(),
        )?;
        let mut transport = TransportConfig::default();
        transport
            .max_concurrent_bidi_streams(1u32.into())
            .max_concurrent_uni_streams(0u32.into())
            .max_idle_timeout(Some(Duration::from_secs(120).try_into()?));
        config.transport = Arc::new(transport);
        Ok(Endpoint::server(config, addr)?)
    }
    pub fn ticket(&self, addr: SocketAddr) -> String {
        format!("droplink:1/{addr}/{}", B64.encode(&self.cert))
    }
}
pub fn parse(ticket: &str) -> Result<(SocketAddr, Vec<u8>)> {
    ensure!(ticket.len() < 4096, "Invalid code");
    let (addr, cert) = ticket
        .trim()
        .strip_prefix("droplink:1/")
        .and_then(|x| x.split_once('/'))
        .ok_or_else(|| anyhow::anyhow!("Invalid connection code"))?;
    Ok((addr.parse()?, B64.decode(cert)?))
}
pub fn fingerprint(cert: &[u8]) -> String {
    blake3::hash(cert).to_hex().as_str().as_bytes()[..24]
        .chunks(4)
        .map(|s| String::from_utf8_lossy(s))
        .collect::<Vec<_>>()
        .join(" ")
}
pub async fn connect(ticket: &str) -> Result<(Endpoint, quinn::Connection)> {
    let (addr, cert) = parse(ticket)?;
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(cert.clone()))?;
    let mut ep = Endpoint::client(
        if addr.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        }
        .parse()?,
    )?;
    let mut client = ClientConfig::with_root_certificates(Arc::new(roots))?;
    let mut transport = TransportConfig::default();
    transport
        .keep_alive_interval(Some(Duration::from_secs(10)))
        .max_idle_timeout(Some(Duration::from_secs(120).try_into()?));
    client.transport_config(Arc::new(transport));
    ep.set_default_client_config(client);
    let conn = ep.connect(addr, "droplink.local")?.await?;
    let matches = conn
        .peer_identity()
        .and_then(|chain| chain.downcast::<Vec<CertificateDer<'static>>>().ok())
        .is_some_and(|chain| chain.first().is_some_and(|leaf| leaf.as_ref() == cert));
    ensure!(
        matches,
        "Receiver certificate differs from the verified certificate"
    );
    Ok((ep, conn))
}
