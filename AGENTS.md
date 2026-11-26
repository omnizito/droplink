Work in the existing checkout. The Rust library owns protocol validation, cryptography, discovery and disk I/O. Keep desktop and iOS on one wire protocol. Treat names, offsets, mDNS records and file offers as untrusted.

Use the locked dependencies. Run `npm ci`, `npm run check`, `npm run build`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo test --workspace --locked`. The desktop checks require the native dependencies in docs/build.md. Record the OS, test and target for platform claims. A simulator build, unsigned archive, signed IPA and physical device transfer provide different evidence.

Keep test peers and generated payloads in temporary directories. Never introduce mock devices or synthetic progress into the app.
