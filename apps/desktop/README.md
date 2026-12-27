# Anarlog Desktop (GPUI)

Native Windows desktop app for Anarlog, built on GPUI. This directory is its own Cargo
workspace containing `desktop-gpui`, `desktop-runtime`, and `desktop-antigravity`.

## Run

From `apps/desktop/`:

```sh
cargo run --locked
```

The app targets Windows 10/11 x86_64 with the MSVC toolchain pinned by
`rust-toolchain.toml`. Data is stored locally: the SQLite library database, recordings,
attachments, and app settings live under the Anarlog data directory; provider credentials and
session secrets use the Windows credential store. Provider keys and local model paths can be
configured in Settings.

`--profile <directory>` selects an isolated profile directory instead of the default data
location.

## Verify

```sh
cargo fmt --check
cargo clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo test --locked --workspace
cargo build --locked --release
```

CI runs these checks on Windows and uploads `target/release/desktop-gpui.exe`.

## Packaging

`packaging/config/desktop.conf*.json` and `packaging/resources/` hold the Windows packaging
configurations and notification icons. The bundled sqlite-sync license and font notices are
listed in the resource table.
