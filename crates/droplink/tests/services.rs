use droplink::{browser, manual, net::Identity};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test]
async fn manual_discovery_preserves_certificate() {
    let id = Identity::generate().unwrap();
    manual::advertise(&id, 45678).await.unwrap();
    assert_eq!(
        manual::resolve(std::net::Ipv4Addr::LOCALHOST)
            .await
            .unwrap(),
        id.ticket("127.0.0.1:45678".parse().unwrap())
    );
}
#[tokio::test]
async fn https_link_rejects_wrong_token_and_allows_one_download() {
    let ip = droplink::discovery::local_addr(0).unwrap().ip();
    let dir = tempfile::tempdir().unwrap();
    let cert = rcgen::generate_simple_self_signed(vec![ip.to_string()]).unwrap();
    let pem = dir.path().join("cert.pem");
    let key = dir.path().join("key.pem");
    let path = dir.path().join("hello.txt");
    std::fs::write(&pem, cert.cert.pem()).unwrap();
    std::fs::write(&key, cert.key_pair.serialize_pem()).unwrap();
    std::fs::write(&path, b"hello browser").unwrap();
    let link = browser::share(&path, &pem, &key, &ip.to_string())
        .await
        .unwrap();
    #[cfg(unix)]
    {
        std::fs::rename(&path, dir.path().join("renamed")).unwrap();
        std::fs::write(&path, b"different file").unwrap();
    }
    let (addr, route) = link
        .strip_prefix("https://")
        .unwrap()
        .split_once('/')
        .unwrap();
    let mut roots = rustls::RootCertStore::empty();
    roots.add(cert.cert.der().clone()).unwrap();
    let config = rustls::ClientConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    let tls = tokio_rustls::TlsConnector::from(std::sync::Arc::new(config));
    for (route, success) in [("wrong", false), (route, true), (route, false)] {
        let response: std::io::Result<Vec<u8>> = async {
            let conn = tokio::net::TcpStream::connect(addr).await?;
            let mut socket = tls
                .connect(rustls::pki_types::ServerName::IpAddress(ip.into()), conn)
                .await?;
            socket
                .write_all(format!("GET /{route} HTTP/1.1\r\nHost: {addr}\r\n\r\n").as_bytes())
                .await?;
            let mut buf = Vec::new();
            socket.read_to_end(&mut buf).await?;
            Ok(buf)
        }
        .await;
        let data = response.unwrap_or_default();
        assert_eq!(
            data.starts_with(b"HTTP/1.1 200 OK") && data.ends_with(b"hello browser"),
            success
        );
    }
}
