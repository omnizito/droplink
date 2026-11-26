use crate::{net, protocol::*};
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::HashSet,
    future::Future,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::{
    fs::{self, File, OpenOptions},
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    time::timeout,
};
pub type Progress<'a> = &'a (dyn Fn(u64, u64) + Sync);
async fn digest(file: &mut File, len: u64) -> Result<blake3::Hasher> {
    let mut left = len;
    let mut hash = blake3::Hasher::new();
    let mut buf = vec![0; BLOCK];
    while left > 0 {
        let n = file
            .read(&mut buf[..left.min(BLOCK as u64) as usize])
            .await?;
        ensure!(n > 0, "File ended early");
        hash.update(&buf[..n]);
        left -= n as u64;
    }
    Ok(hash)
}
pub async fn send(ticket: &str, path: &Path, progress: Progress<'_>) -> Result<()> {
    send_as(&net::Identity::generate()?, ticket, path, progress).await
}
pub async fn send_as(
    identity: &net::Identity,
    ticket: &str,
    path: &Path,
    progress: Progress<'_>,
) -> Result<()> {
    let archive = if tokio::fs::metadata(path).await?.is_dir() {
        let dir = path.to_owned();
        Some(tokio::task::spawn_blocking(move || crate::folder::pack(&dir)).await??)
    } else {
        None
    };
    let path = archive.as_ref().map_or(path, |(_, p)| p.as_path());
    let mut file = File::open(path).await?;
    let meta = file.metadata().await?;
    ensure!(meta.is_file(), "Choose a regular file");
    let size = meta.len();
    let hash = digest(&mut file, size)
        .await?
        .finalize()
        .to_hex()
        .to_string();
    let offer = Offer {
        version: VERSION,
        name: path
            .file_name()
            .and_then(|v| v.to_str())
            .context("Invalid filename")?
            .into(),
        size,
        hash,
    };
    offer.validate()?;
    let (_ep, conn) = net::connect(ticket).await?;
    let (mut out, mut input) = conn.open_bi().await?;
    write_frame(&mut out, &identity.prove(&conn)?).await?;
    write_frame(&mut out, &offer).await?;
    let (offset, prefix) = match read_frame(&mut input).await? {
        Reply::Ready { offset, prefix } => (offset, prefix),
        Reply::Complete => {
            out.finish()?;
            progress(size, size);
            return Ok(());
        }
        Reply::Rejected => bail!("Receiver declined the file"),
    };
    ensure!(offset <= size, "Invalid resume offset");
    file.rewind().await?;
    let mut done = if digest(&mut file, offset)
        .await?
        .finalize()
        .to_hex()
        .as_str()
        == prefix
    {
        offset
    } else {
        file.rewind().await?;
        0
    };
    write_frame(&mut out, &done).await?;
    progress(done, size);
    let mut buf = vec![0; BLOCK];
    while done < size {
        let n = file
            .read(&mut buf[..(size - done).min(BLOCK as u64) as usize])
            .await?;
        ensure!(n > 0, "Source file changed");
        out.write_all(&buf[..n]).await?;
        done += n as u64;
        progress(done, size);
    }
    out.finish()?;
    ensure!(
        matches!(read_frame(&mut input).await?, Reply::Complete),
        "Missing receipt"
    );
    Ok(())
}

#[derive(Default, Clone)]
pub struct Receiver {
    active: Arc<Mutex<HashSet<String>>>,
    pause: Option<tokio::sync::watch::Receiver<bool>>,
}
struct Reservation(Receiver, String);
impl Drop for Reservation {
    fn drop(&mut self) {
        self.0.active.lock().unwrap().remove(&self.1);
    }
}
impl Receiver {
    pub fn with_pause_control(&self) -> (Self, tokio::sync::watch::Sender<bool>) {
        let (tx, rx) = tokio::sync::watch::channel(false);
        (
            Self {
                active: self.active.clone(),
                pause: Some(rx),
            },
            tx,
        )
    }
    pub async fn receive<F, Fut>(
        &self,
        conn: quinn::Connection,
        dir: &Path,
        approve: F,
        progress: Progress<'_>,
    ) -> Result<PathBuf>
    where
        F: FnOnce(Offer, String) -> Fut,
        Fut: Future<Output = bool>,
    {
        self.receive_messages(conn, dir, approve, progress, |_, _| false)
            .await?
            .context("Expected a file")
    }
    pub async fn receive_messages<F, Fut>(
        &self,
        conn: quinn::Connection,
        dir: &Path,
        approve: F,
        progress: Progress<'_>,
        clipboard: impl FnOnce(&str, String) -> bool,
    ) -> Result<Option<PathBuf>>
    where
        F: FnOnce(Offer, String) -> Fut,
        Fut: Future<Output = bool>,
    {
        let (mut out, mut input) = timeout(Duration::from_secs(10), conn.accept_bi()).await??;
        let proof: crate::security::Proof =
            timeout(Duration::from_secs(10), read_frame(&mut input)).await??;
        let sender_id = proof.verify(&conn)?;
        let request: Request = timeout(Duration::from_secs(10), read_frame(&mut input)).await??;
        let offer = match request {
            Request::File(offer) => offer,
            Request::Text(text) => {
                let accepted = text.version == VERSION && clipboard(&sender_id, text.clipboard);
                write_frame(
                    &mut out,
                    if accepted {
                        &Reply::Complete
                    } else {
                        &Reply::Rejected
                    },
                )
                .await?;
                out.finish()?;
                let _ = out.stopped().await;
                return Ok(None);
            }
        };
        offer.validate()?;
        if !tokio::select! {r=timeout(Duration::from_secs(90),approve(offer.clone(),sender_id))=>r.unwrap_or(false),_=conn.closed()=>bail!("Sender disconnected")}
        {
            write_frame(&mut out, &Reply::Rejected).await?;
            out.finish()?;
            let _ = out.stopped().await;
            bail!("Offer declined or expired")
        }
        ensure!(
            self.active.lock().unwrap().insert(offer.hash.clone()),
            "File already receiving"
        );
        let _guard = Reservation(self.clone(), offer.hash.clone());
        fs::create_dir_all(dir).await?;
        let final_path = dir.join(&offer.name);
        if let Ok(meta) = fs::symlink_metadata(&final_path).await {
            ensure!(
                meta.is_file() && meta.len() == offer.size,
                "Destination name already in use"
            );
            let mut existing = File::open(&final_path).await?;
            ensure!(
                digest(&mut existing, offer.size)
                    .await?
                    .finalize()
                    .to_hex()
                    .as_str()
                    == offer.hash,
                "Destination contents differ"
            );
            write_frame(&mut out, &Reply::Complete).await?;
            out.finish()?;
            let _ = out.stopped().await;
            return Ok(Some(final_path));
        }
        let staging = dir.join(".droplink-partials");
        fs::create_dir_all(&staging).await?;
        ensure!(
            fs::symlink_metadata(&staging).await?.is_dir(),
            "Unsafe staging directory"
        );
        let partial = staging.join(&offer.hash);
        if let Ok(meta) = fs::symlink_metadata(&partial).await {
            ensure!(meta.is_file(), "Unsafe partial file")
        }
        let mut file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(&partial)
            .await?;
        let offset = file.metadata().await?.len();
        ensure!(offset <= offer.size, "Invalid partial length");
        let mut hash = digest(&mut file, offset).await?;
        write_frame(
            &mut out,
            &Reply::Ready {
                offset,
                prefix: hash.finalize().to_hex().to_string(),
            },
        )
        .await?;
        let mut done: u64 = timeout(Duration::from_secs(600), read_frame(&mut input)).await??;
        ensure!(done == offset || done == 0, "Invalid requested offset");
        if done != offset {
            file.set_len(0).await?;
            file.rewind().await?;
            hash = blake3::Hasher::new();
        }

        progress(done, offer.size);
        let mut buf = vec![0; BLOCK];
        let mut pause = self.pause.clone();
        while done < offer.size {
            if let Some(control) = pause.as_mut() {
                control.wait_for(|paused| !*paused).await?;
            }
            let cap = (offer.size - done).min(BLOCK as u64) as usize;
            let n = timeout(Duration::from_secs(60), input.read(&mut buf[..cap]))
                .await??
                .context("Transfer interrupted")?;
            file.write_all(&buf[..n]).await?;
            hash.update(&buf[..n]);
            done += n as u64;
            progress(done, offer.size);
        }
        ensure!(
            timeout(Duration::from_secs(10), input.read(&mut buf[..1]))
                .await??
                .is_none(),
            "Trailing file data"
        );
        if hash.finalize().to_hex().as_str() != offer.hash {
            drop(file);
            fs::remove_file(partial).await?;
            bail!("Integrity check failed")
        }
        file.sync_all().await?;
        drop(file);
        fs::hard_link(&partial, &final_path)
            .await
            .context("Cannot publish file without overwriting")?;
        fs::remove_file(partial).await?;
        write_frame(&mut out, &Reply::Complete).await?;
        out.finish()?;
        let _ = out.stopped().await;
        Ok(Some(final_path))
    }
}
