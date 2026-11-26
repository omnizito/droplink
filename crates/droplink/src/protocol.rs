use anyhow::{ensure, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

pub const VERSION: u8 = 1;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clipboard {
    pub version: u8,
    pub clipboard: String,
}
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
pub enum Request {
    File(Offer),
    Text(Clipboard),
}
pub const BLOCK: usize = 128 * 1024;
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Offer {
    pub version: u8,
    pub name: String,
    pub size: u64,
    pub hash: String,
}
#[derive(Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Reply {
    Ready { offset: u64, prefix: String },
    Rejected,
    Complete,
}
impl Offer {
    pub fn validate(&self) -> Result<()> {
        ensure!(self.version == VERSION, "Unsupported protocol version");
        ensure!(
            self.hash.len() == 64
                && self
                    .hash
                    .bytes()
                    .all(|x| x.is_ascii_digit() || (b'a'..=b'f').contains(&x)),
            "Invalid digest"
        );
        let n = &self.name;
        ensure!(
            !n.is_empty()
                && n.len() <= 240
                && !n.starts_with('.')
                && !n.ends_with(['.', ' '])
                && !n.chars().any(|c| c.is_control()
                    || "/\\:*?\"<>|".contains(c)
                    || ('\u{202a}'..='\u{202e}').contains(&c)
                    || ('\u{2066}'..='\u{2069}').contains(&c)),
            "Unsafe filename"
        );
        let stem = n.split('.').next().unwrap_or("").trim_end().to_uppercase();
        ensure!(
            !matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) && !["LPT", "COM"]
                .iter()
                .any(|prefix| stem
                    .strip_prefix(prefix)
                    .is_some_and(|x| x.chars().count() == 1 && "0123456789¹²³".contains(x))),
            "Reserved filename"
        );
        Ok(())
    }
}
pub async fn write_frame<T: Serialize>(
    out: &mut (impl AsyncWrite + Unpin),
    value: &T,
) -> Result<()> {
    let data = serde_json::to_vec(value)?;
    ensure!(data.len() <= 4096, "Frame too large");
    out.write_u32(data.len() as u32).await?;
    out.write_all(&data).await?;
    Ok(())
}
pub async fn read_frame<T: DeserializeOwned>(input: &mut (impl AsyncRead + Unpin)) -> Result<T> {
    let size = input.read_u32().await?;
    ensure!(size <= 4096, "Frame too large");
    let mut data = vec![0; size as usize];
    input.read_exact(&mut data).await?;
    Ok(serde_json::from_slice(&data)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn frame_has_big_endian_length_including_utf8_bytes() {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, &"é").await.unwrap();
        assert_eq!(&bytes[..4], &[0, 0, 0, 4]);
        let value: String = read_frame(&mut bytes.as_slice()).await.unwrap();
        assert_eq!(value, "é");
    }
    #[test]
    fn accepts_empty_unicode_named_files() {
        let offer = Offer {
            version: VERSION,
            name: "Férias 2026.jpg".into(),
            size: 0,
            hash: blake3::hash(b"").to_hex().to_string(),
        };
        offer.validate().unwrap();
    }
}
