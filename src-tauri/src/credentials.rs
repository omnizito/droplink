use droplink::net::Identity;
use keyring::{Entry, Error};

pub fn identity() -> Result<Identity, String> {
    let entry = Entry::new("org.droplink.transfer", "identity-v1").map_err(|e| e.to_string())?;
    match entry.get_secret() {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| e.to_string()),
        Err(Error::NoEntry) => {
            let id = Identity::generate().map_err(|e| e.to_string())?;
            entry
                .set_secret(&serde_json::to_vec(&id).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            Ok(id)
        }
        Err(e) => Err(e.to_string()),
    }
}
fn entry(ticket: &str) -> Result<Entry, String> {
    let (_, der) = droplink::net::parse(ticket).map_err(|e| e.to_string())?;
    Entry::new(
        "org.droplink.transfer",
        &format!("peer-{}", droplink::net::fingerprint(&der)),
    )
    .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn known(ticket: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, der) = droplink::net::parse(&ticket).map_err(|e| e.to_string())?;
        match entry(&ticket)?.get_secret() {
            Ok(pin) => Ok(pin == der),
            Err(Error::NoEntry) => Ok(false),
            Err(e) => Err(e.to_string()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn remember(ticket: String, trust: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (_, der) = droplink::net::parse(&ticket).map_err(|e| e.to_string())?;
        let record = entry(&ticket)?;
        if trust {
            record.set_secret(&der)
        } else {
            record.delete_credential()
        }
        .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
