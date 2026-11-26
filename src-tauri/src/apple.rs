use std::{
    ffi::{c_char, CStr, CString},
    sync::OnceLock,
};
use tauri::{AppHandle, Emitter};
static APP: OnceLock<AppHandle> = OnceLock::new();
extern "C" {
    fn droplink_bonjour(name: *const c_char, ticket: *const c_char, port: u16);
    fn droplink_shared_dir() -> *mut c_char;
    fn droplink_free(ptr: *mut c_char);
}
pub fn start(app: &AppHandle, name: &str, ticket: &str, port: u16) -> Result<(), String> {
    let _ = APP.set(app.clone());
    let name = CString::new(name).map_err(|e| e.to_string())?;
    let ticket = CString::new(ticket).map_err(|e| e.to_string())?;
    unsafe { droplink_bonjour(name.as_ptr(), ticket.as_ptr(), port) };
    Ok(())
}
#[no_mangle]
pub unsafe extern "C" fn droplink_service_event(json: *const c_char) {
    if json.is_null() {
        return;
    }
    let Ok(event) = serde_json::from_slice::<(String, Option<(String, String, String)>)>(
        unsafe { CStr::from_ptr(json) }.to_bytes(),
    ) else {
        return;
    };
    let Some(app) = APP.get() else { return };
    let (id, raw) = event;
    let peer = raw.and_then(|(name, platform, ticket)| {
        let (_, der) = droplink::net::parse(&ticket).ok()?;
        Some(droplink::discovery::Peer {
            id: id.clone(),
            name,
            platform,
            ticket,
            fingerprint: droplink::net::fingerprint(&der),
        })
    });
    let _ = app.emit("nearby", (id, peer));
}
pub fn shared_dir() -> Option<std::path::PathBuf> {
    unsafe {
        let ptr = droplink_shared_dir();
        if ptr.is_null() {
            return None;
        }
        let path = CStr::from_ptr(ptr).to_string_lossy().into_owned();
        droplink_free(ptr);
        Some(path.into())
    }
}

/// Release only the extension's private copy after the receiver acknowledges it.
pub async fn release_staged_file(path: &std::path::Path) {
    let Some(inbox) = shared_dir() else { return };
    let Ok(relative) = path.strip_prefix(inbox) else {
        return;
    };
    let parts: Vec<_> = relative.components().collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
        || parts[..2]
            .iter()
            .any(|part| uuid::Uuid::parse_str(&part.as_os_str().to_string_lossy()).is_err())
    {
        return;
    }
    if tokio::fs::remove_file(path).await.is_ok() {
        if let Some(item) = path.parent() {
            let _ = tokio::fs::remove_dir(item).await;
            if let Some(batch) = item.parent() {
                let _ = tokio::fs::remove_dir(batch).await;
            }
        }
    }
}
