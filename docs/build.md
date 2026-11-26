# Build and installation

Use the repository root for all commands. Install a current stable Rust toolchain with Cargo, rustfmt and Clippy, and Node.js 24 with npm. Run `npm ci` to install the locked frontend and Tauri CLI.

## Linux

On Ubuntu 24.04 or Debian 13, install the distribution’s build tools and development headers.

```sh
sudo apt install build-essential pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libdbus-1-dev patchelf rpm
npm ci
npm run tauri -- dev
npm run tauri -- build --bundles deb,rpm,appimage
```

On Fedora use the distro packages for gcc, pkgconf, webkit2gtk4.1-devel, gtk3-devel, librsvg2-devel, libayatana-appindicator-gtk3-devel, dbus-devel, rpm-build and patchelf. On Arch or CachyOS use base-devel, pkgconf, webkit2gtk-4.1, libayatana-appindicator, librsvg, dbus and patchelf. Use a desktop Secret Service provider with an unlocked login collection for saved identities and trust records.

Bundles are under `target/release/bundle`. Install a DEB with `sudo apt install ./DropLink_0.1.0_amd64.deb` or an RPM with `sudo dnf install ./DropLink-0.1.0-1.x86_64.rpm`. For AppImage, mark it executable and launch it as your desktop user. The Linux UI uses GTK and WebKitGTK. Debian graphical transfer checks passed under Xvfb (X11) and a headless Weston compositor (Wayland). Physical desktops and distribution-specific integrations still need testing. Builds inherit the libc baseline of the build machine.

The Arch recipe builds the current checkout with the repository lockfiles.

```sh
cd packaging/arch
makepkg -si
```

For Thunar’s Send To menu, install `packaging/linux/droplink-send.desktop` under `~/.local/share/Thunar/sendto/`. This expects `droplink-app` on PATH. Files supplied on the command line appear in the selection for review.

## Windows 10 and 11

Install Microsoft Visual Studio Build Tools with Desktop development with C++, the Windows SDK, WebView2 Runtime, Node.js and stable MSVC Rust. In a developer shell run:

```powershell
npm ci
npm run tauri -- dev
npm run tauri -- build --bundles nsis,msi
```

The Windows workflow targets x64 and builds the NSIS EXE and WiX MSI. Release signing requires the publisher’s code-signing configuration. For Explorer integration, run the optional script with the installed executable path. For an inbound UDP rule run in an elevated shell with `-PrivateFirewall` and confirm the interactive prompt. The rule applies to that program, private profiles and the local subnet.

```powershell
.\packaging\windows\integrate.ps1 -Executable 'C:\Path\To\droplink-app.exe' -Explorer
```

## iPhone and iPad

Use macOS with Xcode, Command Line Tools, CocoaPods, XcodeGen, Node.js and Rust. The checked-in project is `src-tauri/gen/apple/droplink-app.xcodeproj`. The app and Share extension share an App Group. Both targets need provisioning for that group. Build instructions assume iOS 15 or later.

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
npm ci
npm run build
ruby platform/ios/configure.rb
npm run tauri -- ios dev --open
```

Keep the Tauri command running while building from Xcode. If regenerating the base project after a Tauri upgrade, run `npm run tauri -- ios init` followed by `ruby platform/ios/configure.rb` to restore the native integration and extension. XcodeGen rebuilds the project from `project.yml`.

1. Add your Apple account in Xcode Settings. Choose the app scheme and a connected iPhone or iPad with Developer Mode enabled.
2. In Signing & Capabilities, select your team for the application and extension. Use a unique app identifier, its `.share` child and a matching `group.<app identifier>` App Group. Keep the Tauri config, project settings and both entitlements consistent. Apple account capabilities determine whether App Groups can be provisioned.
3. Build and Run. Allow Local Network access. Allow camera access when scanning a code. In Files or Photos, select Share → DropLink, then open DropLink to choose the receiver. Received files are in the app’s Documents/DropLink directory under On My iPhone or On My iPad.
4. For build verification without signing, run `npm run tauri -- ios build --target aarch64 --no-sign --archive-only --ci`. The resulting unsigned archive is a build artifact and cannot be installed directly on a device.
5. To export a signed IPA, archive for a generic iOS device, then use Xcode Organizer’s Distribute App and select the distribution method matching both provisioning profiles. For ad hoc distribution the destination device must be registered.

The optional manual Actions job uses repository secrets `APPLE_DEVELOPMENT_TEAM`, `APPLE_CERTIFICATE` (base64 PKCS#12), `APPLE_CERTIFICATE_PASSWORD`, `IOS_APP_PROFILE` and `IOS_SHARE_PROFILE` (base64 provisioning profiles). Use a distribution certificate and release-testing profiles with the correct App Group. Start **Build and test** with **Export a signed iOS application** enabled. Signing materials belong in GitHub encrypted secrets.

## Tests

```sh
npm run check
npm run build
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo run --release -p droplink --example bench -- 1024
```

The workspace test command builds the native shell and requires its platform dependencies. `cargo test --locked -p droplink` exercises the independent networking library. The HTTPS and discovery integration tests require an IPv4 network interface and permission to bind local sockets.



The Linux GUI regression test starts the real application, reads its local connection code through the accessibility tree, sends a file from the CLI, approves it in the GUI and checks its contents and history entry. With both release binaries built and `python3-pyatspi`, `xvfb`, `xauth` and `dbus-x11` installed, run:

```sh
xvfb-run -a dbus-run-session -- /usr/bin/python3 tests/linux_desktop.py target/release/droplink-app target/release/droplink
```
