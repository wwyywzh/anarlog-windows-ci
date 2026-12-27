# Anarlog for Windows

Anarlog is a local-first desktop meeting recorder and note-taker for Windows 10/11 (x86_64).
It records your microphone and speaker audio locally, transcribes meetings, keeps notes,
transcripts, Memos, folders, and attachments in a local SQLite database, and lets you use
cloud or local AI providers with your own keys.

## Scope

- Windows `x86_64-pc-windows-msvc` only. There are no macOS, Linux, mobile, watch, web, API,
  billing, telemetry, or updater components.
- Recording and playback, Memos, SQLite storage and folders, search and export, tray and
  shortcuts, app lock, speech-to-text, call detection and dictation, AI summaries, templates,
  chat, bring-your-own-key providers, local LLM, and local Whisper transcription remain.
- Everything needed to work offline is local: recordings are files, notes live in SQLite, and
  provider credentials are stored through the Windows credential store.

## Layout

- `apps/desktop/`: GPUI native desktop application (`desktop-gpui`), its runtime
  (`desktop-runtime`), Antigravity integration, locales, packaging configs and resources.
- `crates/`: shared local Rust crates (audio capture, transcription, detection, database,
  templates, AI providers, export, storage and identity).
- `packages/design-system/src/tokens.css`: theme tokens compiled into the desktop app.
- `apps/desktop/packaging/`: Windows packaging configuration and notification icons.

## Build and test

Install the Rust toolchain pinned by `apps/desktop/rust-toolchain.toml` and the MSVC build
tools, then run from `apps/desktop/`:

```sh
cargo check --locked
cargo clippy --locked --workspace --all-targets --no-deps -- -D warnings
cargo test --locked --workspace
cargo build --locked --release
```

The release executable is `apps/desktop/target/release/desktop-gpui.exe`.
CI (`.github/workflows/windows_ci.yaml`) runs Clippy, the desktop workspace tests, and the
release build on `windows-latest`.

## License

MIT. Third-party notices and source attributions are in `LICENSING.md` and crate
`PROVENANCE.md` files.
