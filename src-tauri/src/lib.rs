#[cfg(target_os = "ios")]
mod apple;
mod credentials;
use droplink::{discovery, net, transfer};
use serde::Serialize;
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tokio::sync::{oneshot, Semaphore};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Default)]
struct Host {
    launch_files: Mutex<Vec<PathBuf>>,
    clipboard_sender: Mutex<String>,
    identity: Mutex<Option<net::Identity>>,
    online: Mutex<bool>,
    directory: Mutex<PathBuf>,
    offers: Mutex<HashMap<String, oneshot::Sender<bool>>>,
    lanes: std::sync::OnceLock<Semaphore>,
    inbound_pauses: Mutex<HashMap<String, tokio::sync::watch::Sender<bool>>>,
    jobs: Mutex<HashMap<String, CancellationToken>>,
}
#[derive(Serialize, Clone)]
struct Local {
    sender_id: String,
    ticket: String,
    fingerprint: String,
    directory: PathBuf,
}
#[derive(Serialize, Clone)]
struct Update {
    id: String,
    name: String,
    direction: String,
    status: String,
    done: u64,
    total: u64,
    error: String,
}
fn update(
    app: &AppHandle,
    id: &str,
    name: &str,
    dir: &str,
    status: &str,
    bytes: (u64, u64),
    error: String,
) {
    let _ = app.emit(
        "transfer",
        Update {
            id: id.into(),
            name: name.into(),
            direction: dir.into(),
            status: status.into(),
            done: bytes.0,
            total: bytes.1,
            error,
        },
    );
}
fn meter<'a>(
    app: &'a AppHandle,
    id: &'a str,
    name: &'a Mutex<String>,
    dir: &'a str,
) -> impl Fn(u64, u64) + Sync + 'a {
    let tick = Mutex::new(None::<Instant>);
    move |done, total| {
        let mut last = tick.lock().unwrap();
        if done == total || last.is_none_or(|t| t.elapsed() >= Duration::from_millis(150)) {
            *last = Some(Instant::now());
            update(
                app,
                id,
                &name.lock().unwrap(),
                dir,
                "active",
                (done, total),
                String::new(),
            )
        }
    }
}
#[tauri::command]
async fn start(
    app: AppHandle,
    host: State<'_, Arc<Host>>,
    name: String,
    directory: Option<PathBuf>,
) -> Result<Local, String> {
    let identity = match tauri::async_runtime::spawn_blocking(credentials::identity)
        .await
        .map_err(err)?
    {
        Ok(id) => id,
        Err(_) => {
            let _ = app.emit(
                "notice",
                "Credential store unavailable. Using a temporary device identity.",
            );
            net::Identity::generate().map_err(err)?
        }
    };
    let endpoint = identity.listen("0.0.0.0:0".parse().unwrap()).map_err(err)?;
    let port = endpoint.local_addr().map_err(err)?.port();
    let directory = match directory {
        Some(dir) => dir,
        None if cfg!(target_os = "ios") => app.path().document_dir().map_err(err)?.join("DropLink"),
        None => app
            .path()
            .download_dir()
            .or_else(|_| app.path().home_dir().map(|dir| dir.join("Downloads")))
            .map_err(err)?
            .join("DropLink"),
    };
    tokio::fs::create_dir_all(&directory).await.map_err(err)?;
    let addr = discovery::local_addr(port).map_err(err)?;
    {
        let mut online = host.online.lock().unwrap();
        if *online {
            return Err("Already started".into());
        }
        *online = true;
    }
    *host.directory.lock().unwrap() = directory.clone();
    *host.identity.lock().unwrap() = Some(identity.clone());
    if let Err(e) = droplink::manual::advertise(&identity, port).await {
        let _ = app.emit(
            "notice",
            format!("Manual IP discovery unavailable: {e}. Use a connection code."),
        );
    }
    let local = Local {
        sender_id: identity.sender_id().map_err(err)?,
        ticket: identity.ticket(addr),
        fingerprint: net::fingerprint(&identity.cert),
        directory,
    };
    #[cfg(target_os = "ios")]
    apple::start(&app, &name, &local.ticket, port)?;
    #[cfg(not(target_os = "ios"))]
    match discovery::announce(&identity, &name, port) {
        Ok((daemon, own)) => {
            let handle = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = discovery::browse(&daemon, &own, |id, peer| {
                    let _ = handle.emit("nearby", (id, peer));
                })
                .await;
            });
        }
        Err(e) => {
            let _ = app.emit(
                "notice",
                format!("Discovery unavailable: {e}. Use a connection code."),
            );
        }
    }
    let state = Arc::clone(host.inner());
    let receiver = transfer::Receiver::default();
    let slots = Arc::new(Semaphore::new(8));
    tauri::async_runtime::spawn(async move {
        while let Some(incoming) = endpoint.accept().await {
            let Ok(permit) = slots.clone().try_acquire_owned() else {
                incoming.refuse();
                continue;
            };
            let state = state.clone();
            let app = app.clone();
            let receiver = receiver.clone();
            tauri::async_runtime::spawn(async move {
                let _permit = permit;
                let Ok(conn) = incoming.await else { return };
                let addr = conn.remote_address();
                let id = Uuid::new_v4().to_string();
                let filename = Mutex::new(String::new());
                let size = Mutex::new(0);
                let dir = state.directory.lock().unwrap().clone();
                let (receiver, pause) = receiver.with_pause_control();
                state
                    .inbound_pauses
                    .lock()
                    .unwrap()
                    .insert(id.clone(), pause);
                let cancel = CancellationToken::new();
                state
                    .jobs
                    .lock()
                    .unwrap()
                    .insert(id.clone(), cancel.clone());
                let progress = meter(&app, &id, &filename, "receive");
                let receive = receiver.receive_messages(
                    conn,
                    &dir,
                    |offer, sender| {
                        *filename.lock().unwrap() = offer.name.clone();
                        *size.lock().unwrap() = offer.size;
                        let (tx, rx) = oneshot::channel();
                        state.offers.lock().unwrap().insert(id.clone(), tx);
                        let _ = app.emit("offer", (&id, format!("{addr} · {sender}"), offer));
                        async { rx.await.unwrap_or(false) }
                    },
                    &progress,
                    |sender, text| {
                        state.clipboard_sender.lock().unwrap().as_str() == sender
                            && app.clipboard().write_text(text).is_ok()
                    },
                );
                let result = tokio::select! {_=cancel.cancelled()=>Err(std::io::Error::other("Cancelled by receiver").into()),result=receive=>result};
                state.jobs.lock().unwrap().remove(&id);
                state.inbound_pauses.lock().unwrap().remove(&id);
                state.offers.lock().unwrap().remove(&id);
                if !filename.lock().unwrap().is_empty() {
                    let n = *size.lock().unwrap();
                    let msg = result.err().map(|e| e.to_string()).unwrap_or_default();
                    update(
                        &app,
                        &id,
                        &filename.lock().unwrap(),
                        "receive",
                        if msg.is_empty() {
                            "complete"
                        } else if cancel.is_cancelled() {
                            "cancelled"
                        } else {
                            "failed"
                        },
                        (n, n),
                        msg,
                    );
                }
            });
        }
    });
    Ok(local)
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
#[tauri::command]
fn answer(state: State<Arc<Host>>, id: String, accept: bool) -> Result<(), String> {
    state
        .offers
        .lock()
        .unwrap()
        .remove(&id)
        .ok_or("Offer expired")?
        .send(accept)
        .map_err(|_| "Offer expired".into())
}
#[tauri::command]
async fn send_file(
    app: AppHandle,
    state: State<'_, Arc<Host>>,
    id: String,
    ticket: String,
    path: PathBuf,
) -> Result<(), String> {
    let identity = state
        .identity
        .lock()
        .unwrap()
        .clone()
        .ok_or("Receiver is offline")?;
    let cancel = CancellationToken::new();
    {
        let mut jobs = state.jobs.lock().unwrap();

        if jobs.contains_key(&id) {
            return Err("Already sending".into());
        }
        jobs.insert(id.clone(), cancel.clone());
    }
    let name = Mutex::new(
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    );
    let progress = meter(&app, &id, &name, "send");
    let capacity = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(2, 8);
    let lanes = state.lanes.get_or_init(|| Semaphore::new(capacity));
    let run = async {
        let meta = tokio::fs::metadata(&path).await.map_err(err)?;
        let weight = if meta.is_dir() || meta.len() > 64 * 1024 * 1024 {
            2
        } else {
            1
        };
        let _permit = lanes.acquire_many(weight).await.map_err(err)?;
        transfer::send_as(&identity, &ticket, &path, &progress)
            .await
            .map_err(err)
    };
    let result = tokio::select! {_=cancel.cancelled()=>Err("Stopped".into()),r=run=>r};
    state.jobs.lock().unwrap().remove(&id);
    #[cfg(target_os = "ios")]
    if result.is_ok() {
        apple::release_staged_file(&path).await;
    }
    result
}
#[tauri::command]
fn pause_receive(state: State<Arc<Host>>, id: String, paused: bool) -> Result<(), String> {
    state
        .inbound_pauses
        .lock()
        .unwrap()
        .get(&id)
        .ok_or("Transfer has ended")?
        .send(paused)
        .map_err(err)
}
#[tauri::command]
fn stop(state: State<Arc<Host>>, id: String) {
    if let Some(t) = state.jobs.lock().unwrap().get(&id) {
        t.cancel()
    }
}
#[tauri::command]
async fn resolve_ip(ip: std::net::Ipv4Addr) -> Result<String, String> {
    droplink::manual::resolve(ip).await.map_err(err)
}
#[tauri::command]
fn inspect(ticket: String) -> Result<String, String> {
    net::parse(&ticket)
        .map(|(_, c)| net::fingerprint(&c))
        .map_err(err)
}
#[tauri::command]
fn clipboard_source(state: State<Arc<Host>>, sender: String) -> Result<(), String> {
    if !sender.is_empty()
        && (sender.len() != 29
            || !sender
                .split(' ')
                .all(|g| g.len() == 4 && g.bytes().all(|b| b.is_ascii_hexdigit())))
    {
        return Err("Enter the sender fingerprint shown in Settings.".into());
    }
    *state.clipboard_sender.lock().unwrap() = sender.to_ascii_lowercase();
    Ok(())
}
#[tauri::command]
async fn sync_clipboard(
    app: AppHandle,
    state: State<'_, Arc<Host>>,
    ticket: String,
) -> Result<(), String> {
    if !credentials::known(ticket.clone()).await? {
        return Err("Trust the verified receiving device first".into());
    }
    let identity = state
        .identity
        .lock()
        .unwrap()
        .clone()
        .ok_or("Start the receiver first")?;
    let text = app.clipboard().read_text().map_err(err)?;
    if text.len() > 3500 {
        return Err("Clipboard sync supports short text up to 3500 bytes".into());
    }
    let (_ep, conn) = net::connect(&ticket).await.map_err(err)?;
    let (mut out, mut input) = conn.open_bi().await.map_err(err)?;
    use droplink::protocol::{read_frame, write_frame, Clipboard, Reply, VERSION};
    write_frame(&mut out, &identity.prove(&conn).map_err(err)?)
        .await
        .map_err(err)?;
    write_frame(
        &mut out,
        &Clipboard {
            version: VERSION,
            clipboard: text,
        },
    )
    .await
    .map_err(err)?;
    out.finish().map_err(err)?;
    if !matches!(read_frame(&mut input).await.map_err(err)?, Reply::Complete) {
        return Err("Receiver has not enabled clipboard sync for this sender".into());
    }
    Ok(())
}
#[tauri::command]
async fn browser_link(
    path: PathBuf,
    certificate: PathBuf,
    key: PathBuf,
    hostname: String,
) -> Result<String, String> {
    droplink::browser::share(&path, &certificate, &key, &hostname)
        .await
        .map_err(err)
}
#[tauri::command]
fn shared_files() -> Result<Vec<PathBuf>, String> {
    #[cfg(target_os = "ios")]
    {
        let Some(root) = apple::shared_dir() else {
            return Ok(vec![]);
        };
        if !root.is_dir() {
            return Ok(vec![]);
        }
        let mut paths = Vec::new();
        for batch in std::fs::read_dir(root).map_err(err)?.flatten() {
            for item in std::fs::read_dir(batch.path()).map_err(err)?.flatten() {
                for file in std::fs::read_dir(item.path()).map_err(err)?.flatten() {
                    paths.push(file.path())
                }
            }
        }
        return Ok(paths);
    }
    #[cfg(not(target_os = "ios"))]
    Ok(vec![])
}
#[tauri::command]
fn launch_files(state: State<Arc<Host>>) -> Vec<PathBuf> {
    std::mem::take(&mut *state.launch_files.lock().unwrap())
}
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn arguments(args: impl Iterator<Item = String>, cwd: &std::path::Path) -> Vec<PathBuf> {
    args.skip(1)
        .map(|s| cwd.join(s))
        .filter(|p| p.is_file() || p.is_dir())
        .collect()
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    let state = Host::default();
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    let builder = {
        *state.launch_files.lock().unwrap() = arguments(
            std::env::args(),
            &std::env::current_dir().unwrap_or_default(),
        );
        builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let paths = arguments(args.into_iter(), std::path::Path::new(&cwd));
            app.state::<Arc<Host>>()
                .launch_files
                .lock()
                .unwrap()
                .extend(paths);
            let _ = app.emit("launch-files", ());
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
    };
    #[cfg(target_os = "ios")]
    let builder = builder.plugin(tauri_plugin_barcode_scanner::init());
    builder
        .setup(|_app| {
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                let app = _app;
                use tauri::menu::{Menu, MenuItem};
                let show = MenuItem::with_id(app, "show", "Open DropLink", true, None::<&str>)?;
                let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
                let menu = Menu::with_items(app, &[&show, &quit])?;
                let mut tray = tauri::tray::TrayIconBuilder::new()
                    .tooltip("DropLink")
                    .menu(&menu);
                if let Some(icon) = app.default_window_icon() {
                    tray = tray.icon(icon.clone())
                }
                tray.on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            }
            Ok(())
        })
        .manage(Arc::new(state))
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            clipboard_source,
            sync_clipboard,
            browser_link,
            launch_files,
            shared_files,
            start,
            answer,
            send_file,
            stop,
            pause_receive,
            resolve_ip,
            inspect,
            credentials::known,
            credentials::remember
        ])
        .run(tauri::generate_context!())
        .expect("Could not launch DropLink");
}
