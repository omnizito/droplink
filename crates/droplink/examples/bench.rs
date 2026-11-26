//! End-to-end loopback measurement including both hashes, TLS, file I/O and publication.
use anyhow::{ensure, Result};
use droplink::{
    net::Identity,
    transfer::{send, Receiver},
};
use std::time::Instant;
#[tokio::main]
async fn main() -> Result<()> {
    let mib: u64 = std::env::args().nth(1).unwrap_or("256".into()).parse()?;
    let size = mib
        .checked_mul(1 << 20)
        .ok_or_else(|| anyhow::anyhow!("Size overflow"))?;
    let src = tempfile::tempdir()?;
    let dst = tempfile::tempdir()?;
    let path = src.path().join("payload.bin");
    std::fs::File::create(&path)?.set_len(size)?;
    let id = Identity::generate()?;
    let ep = id.listen("127.0.0.1:0".parse()?)?;
    let ticket = id.ticket(ep.local_addr()?);
    let start = Instant::now();
    let server = async {
        let conn = ep.accept().await.unwrap().await?;
        Receiver::default()
            .receive(conn, dst.path(), |_, _| async { true }, &|_, _| {})
            .await
    };
    let (_, file) = tokio::try_join!(send(&ticket, &path, &|_, _| {}), server)?;
    let elapsed = start.elapsed().as_secs_f64();
    ensure!(file.metadata()?.len() == size, "Wrong received size");
    println!(
        "{mib} MiB in {elapsed:.3} s ({:.1} MiB/s)",
        mib as f64 / elapsed
    );
    Ok(())
}
