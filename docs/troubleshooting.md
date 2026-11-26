# Troubleshooting

**No nearby devices.** Open DropLink on both ends, connect them to the same LAN and allow local-network access. Guest Wi-Fi often isolates clients. DNS-SD uses UDP 5353. Manual IPv4 discovery uses UDP 45321, and QUIC uses the port advertised by the receiver. A local-only firewall rule tied to the application can accommodate its dynamic QUIC port. If multicast is filtered, use the receiver’s address or connection code. On multihomed systems, use the receiving interface’s IPv4 address.

**The fingerprint changed.** Stop and compare the code directly with the receiver. A locked credential store, a new installation or a reset identity can change the certificate. Explicitly verify a new certificate before remembering it.

**Transfer interrupted.** Reconnect both devices. Use Resume or select the same source again. The receiver requests approval and verifies existing partial data under `.droplink-partials`. A matching completed file can acknowledge a retried delivery. A different file with the same name requires renaming or moving one of the files. Use an app-controlled destination on a filesystem that supports hard links; FAT and some network shares lack this operation.

**A folder needs free space.** Folder sends create a temporary, uncompressed tar archive on the sender. The receiver downloads it as one file. An interrupted transfer can resume if the folder contents and metadata still yield the same archive digest.

**iOS stops sending in the background.** Return to the foreground and keep the app open. The outbox retains interrupted sends and reuses the verified connection code. If the receiver restarted on another port, select it again. The Share extension imports into the App Group before handing off to the main app. Check both provisioning profiles and App Group entitlements if files do not appear.

**A browser link fails.** Use the configured hostname on the same LAN. The certificate chain and hostname must validate in the recipient’s browser. Generate a fresh link after five minutes or after it is used. A browser download interrupted after it starts also needs a new link.

**Linux GUI launch fails.** Install the full WebKitGTK 4.1 runtime, its subprocess executables and GTK dependencies through your distro’s package manager. Start the app as a regular user inside a graphical desktop and D-Bus session. The CLI can exercise discovery, consent and transfers independently.
