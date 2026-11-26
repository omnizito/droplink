# Architecture

The Cargo workspace has a portable library and command-line client in `crates/droplink`, and a native application in `src-tauri`. Both use the same wire implementation.

| Component | Responsibility |
| --- | --- |
| protocol | Bounded frames, version negotiation by exact version, digest and filename validation |
| net and security | Per-device P-256 identity, exact certificate pinning, QUIC endpoint and TLS-exporter-bound sender proofs |
| discovery and manual | DNS-SD publication and browsing, address selection and unicast bootstrap |
| transfer and folder | Asynchronous file streaming, resumable partials, integrity verification and deterministic folder ordering |
| browser | Optional single-use HTTPS downloads |
| Tauri host and credentials | OS credential store, bounded admission, cancellation, offers, transfer events, tray, clipboard and native dialogs |
| Svelte interface | Device selection, fingerprint comparison, transfer queue, persisted history, preferences and foreground recovery |
| iOS native sources | Bonjour via Foundation, app-group inbox and Share extension for Files and Photos |

Transfer buffers are 128 KiB per stream, in addition to Quinn’s flow-control buffers. Hashing requires a source pass before sending. Folder transfer creates a temporary tar file on disk and excludes symlinks and special files. The receiver saves the archive intact. Disk space and filesystem limits apply.

The native host admits eight inbound sessions. Its outbound semaphore scales from two to eight slots with available parallelism. Folders and files above 64 MiB consume two slots. QUIC handles network congestion. File progress events are coalesced at 150 ms intervals. Discovery and file updates use events.

The desktop host keeps private identity material in Windows Credential Manager or Linux Secret Service. iOS uses Keychain. A locked or unavailable credential service permits a temporary identity with a visible notice. Trusted receiver records contain the verified public certificate. Clipboard reception requires separate, session-scoped enrollment of the sender fingerprint; the sender explicitly syncs short text to a trusted receiver.

The WebView stores settings, the recent 100 history entries and pending transfer references locally. File data flows between Rust and disk. The Share extension stages a group of attachments, then renames it into the shared inbox. Open the containing app to review and send. iOS can suspend sockets and file access in the background. Reconnection negotiates the saved offset again.
