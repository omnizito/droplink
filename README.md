# DropLink

DropLink sends files directly between devices on a local network. It uses Rust, QUIC and TLS 1.3 with a Tauri 2 and Svelte interface. Transfers work offline. There is also a Rust CLI for headless machines.

## Download

Find desktop installers in [GitHub Releases](https://github.com/omnizito/droplink/releases). Linux builds use DEB, RPM and AppImage. Windows builds use NSIS (EXE) and MSI. See the [build and installation guide](docs/build.md) for iPhone and iPad setup with Xcode.

## Send a file

Open DropLink on both devices on the same LAN. Drop files on the sender, select the receiver and compare its connection fingerprint on both screens. Choose **Send** and accept the offer on the receiver. A completed transfer has a verified BLAKE3 digest.

If discovery is unavailable, choose **My code** on the receiver and **Connect manually** on the sender. Paste the connection code, enter the receiver’s IPv4 address, or use the camera scanner on iOS. Treat device names as display labels. Fingerprint comparison authenticates the first connection. **Remember verified device** saves the certificate in the platform credential store.

The interface supports multiple files, folder archives, progress, pause, resume, cancellation, transfer history, notifications and light, dark and system themes. Desktop users can choose a download folder. The iOS project includes a share extension, a Files and Photos picker, native Bonjour discovery and app-group staging.

## Run from source

Install Rust stable and Node.js 24. For the graphical app, install the native dependencies for your OS. [Build and installation guide](docs/build.md)

```sh
npm ci
npm run tauri -- dev
```

For a Rust-only transfer, run the receiver first and share its printed connection code through a trusted channel.

```sh
cargo run --release -p droplink -- receive ~/Downloads/DropLink
cargo run --release -p droplink -- send '<receiver connection code>' ./example.pdf
```

The receiver displays the sender fingerprint, filename, size and a one-time approval phrase. The sender reports delivery after the receiver verifies and publishes the completed file.

## Optional sharing

- **Clipboard.** In the receiver’s Settings, enable the sender fingerprint shown on the sender’s Settings page. On the sender, open a previously verified, remembered receiver and select **Sync clipboard text**. This is an explicit text sync, with no background clipboard monitoring.
- **Browser downloads.** Configure a LAN hostname and matching TLS certificate chain and private key in desktop Settings. The receiving browser must trust the certificate. Select one file and choose **Browser download**. The QR link grants one download for five minutes.
- **Folders.** Directories travel as tar archives. DropLink leaves extraction to the recipient. Regular files stream without a temporary source copy.

## Verification status

Linux verification includes real transfers between CLI processes, DNS-SD discovery, unicast discovery, verified HTTPS downloads, denied transfers, integrity failure and interruption recovery. On x86-64 Debian 13, native WebView tests under X11 and Wayland accepted a CLI transfer, compared the saved bytes, and found the file in History. The AppImage also passed this flow under X11. The build produces Debian, RPM and AppImage packages. Other Linux distributions require validation.

The Windows x64 CLI and graphical executable cross-compiled on Linux, and the NSIS build produced an unsigned EXE installer. A Windows CLI run under Wine 10 stopped with socket error 10045. Windows 10 and 11 execution, native installers, iOS compilation, Apple signing, extension provisioning and physical cross-platform transfers still require testing. GitHub Actions defines separate desktop and iOS jobs. The Xcode project contains an iOS application and embedded Share extension. A signed, installable IPA requires an Apple signing identity and matching profiles. See [build instructions](docs/build.md) and [performance measurements](docs/performance.md).

[Architecture](docs/architecture.md) · [Protocol v1](docs/protocol.md) · [Troubleshooting](docs/troubleshooting.md) · [MIT license](LICENSE)
