//! A single-use, TLS-only download for browsers on the LAN.
use anyhow::{ensure, Context, Result};
use rustls::pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
    sync::Semaphore,
    time::{timeout, Instant},
};
use tokio_rustls::TlsAcceptor;

pub async fn share(file: &Path, certificate: &Path, key: &Path, hostname: &str) -> Result<String> {
    ensure!(
        !hostname.is_empty()
            && hostname.len() <= 253
            && hostname
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'.' || c == b'-'),
        "Enter a LAN hostname or IPv4 address"
    );
    let filename = file
        .file_name()
        .and_then(|x| x.to_str())
        .context("Invalid filename")?
        .bytes()
        .map(|b| format!("%{b:02X}"))
        .collect::<String>();
    let source = File::open(file).await?;
    ensure!(
        source.metadata().await?.is_file(),
        "Choose one regular file"
    );
    let file = Arc::new(source);
    let certs = CertificateDer::pem_file_iter(certificate)?.collect::<Result<Vec<_>, _>>()?;
    let key = PrivateKeyDer::from_pem_file(key)?;
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])?
    .with_no_client_auth()
    .with_single_cert(certs, key)?;
    let listener = TcpListener::bind(crate::discovery::local_addr(0)?).await?;
    let token = uuid::Uuid::new_v4().simple().to_string();
    let route = format!("/download/{token}");
    let link = format!(
        "https://{hostname}:{}{route}",
        listener.local_addr()?.port()
    );
    let accept = TlsAcceptor::from(Arc::new(config));
    let used = Arc::new(AtomicBool::new(false));
    let slots = Arc::new(Semaphore::new(4));
    tokio::spawn(async move {
        let until = Instant::now() + Duration::from_secs(300);
        while let Ok(Ok((sock, _))) = tokio::time::timeout_at(until, listener.accept()).await {
            if used.load(Ordering::Acquire) {
                break;
            }
            let Ok(permit) = slots.clone().try_acquire_owned() else {
                continue;
            };
            let accept = accept.clone();
            let route = route.clone();
            let file = file.clone();
            let filename = filename.clone();
            let used = used.clone();
            tokio::spawn(async move {
                let _permit = permit;
                let _ = serve_download(accept, sock, &route, &file, &filename, &used, until).await;
            });
        }
    });
    Ok(link)
}

async fn serve_download(
    accept: TlsAcceptor,
    sock: tokio::net::TcpStream,
    route: &str,
    file: &File,
    filename: &str,
    used: &AtomicBool,
    until: Instant,
) -> Result<()> {
    let mut tls = timeout(Duration::from_secs(8), accept.accept(sock)).await??;
    let request = timeout(Duration::from_secs(5), async {
        let mut buf = Vec::new();
        let mut block = [0; 1024];
        while buf.len() < 8192 {
            let n = tls.read(&mut block).await?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&block[..n]);
            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                return Ok::<_, std::io::Error>(buf);
            }
        }
        Ok(Vec::new())
    })
    .await??;
    let expected = format!("GET {route} HTTP/1.1\r\n");
    if Instant::now() >= until
        || !request.starts_with(expected.as_bytes())
        || used.swap(true, Ordering::AcqRel)
    {
        tls.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n")
            .await?;
        tls.shutdown().await?;
        return Ok(());
    }
    let mut src = file.try_clone().await?;
    let size = src.metadata().await?.len();
    let header=format!("HTTP/1.1 200 OK\r\nContent-Disposition: attachment; filename*=UTF-8''{filename}\r\nContent-Type: application/octet-stream\r\nX-Content-Type-Options: nosniff\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n");
    tls.write_all(header.as_bytes()).await?;
    tokio::io::copy(&mut (&mut src).take(size), &mut tls).await?;
    tls.shutdown().await?;
    Ok(())
}
