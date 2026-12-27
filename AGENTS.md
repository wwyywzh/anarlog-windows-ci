# Repository guide

Anarlog is a Windows-only (`x86_64-pc-windows-msvc`) local-first desktop meeting recorder and
note-taker. Keep the codebase free of macOS, Linux, mobile, watchOS, web, API, billing,
telemetry, updater, and changelog components.

## Layout

- `apps/desktop/`: standalone Cargo workspace for the GPUI desktop app (`desktop-gpui`),
  `desktop-runtime`, and `desktop-antigravity`, with its own `Cargo.toml`, `Cargo.lock`,
  `rust-toolchain.toml`, locales, and packaging configuration.
- `crates/*`: shared Rust library crates. `Cargo.toml` at the repository root is a separate
  workspace for these crates.
- `packages/design-system/src/tokens.css`: theme tokens read by `apps/desktop/build.rs`.
- `.github/workflows/windows_ci.yaml`: authoritative CI on `windows-latest`.

## What to preserve

Recording and playback, Memos, SQLite storage, folders, search and export, tray and shortcuts,
app lock, speech-to-text, call detection and dictation, AI summaries, templates, chat,
bring-your-own-key providers, local LLM, and local Whisper transcription.

Do not reintroduce calendar, contacts, tasks, accounts/paywalls, CloudSync/E2EE product
features, teams, sharing, insights, imports, CRM, telemetry, updater, or changelog components.

## Commands

Run desktop checks from `apps/desktop/`:

- `cargo fmt --check`
- `cargo check --locked`
- `cargo clippy --locked --workspace --all-targets --no-deps -- -D warnings`
- `cargo test --locked --workspace`
- `cargo build --locked --release`

Run shared-crate checks from the repository root with `cargo test --locked --workspace`.
Always keep `apps/desktop/Cargo.lock` in sync when changing desktop dependencies.

## Conventions

- Target Windows x86_64 only. Use Windows native APIs directly; do not add `cfg(target_os = ...)`
  branches for other platforms or non-Windows fallbacks.
- Keep credentials in the Windows credential store/DPAPI helpers and user data in local SQLite
  and local files. Do not add hosted services or background phone-home behavior.
- Preserve existing public APIs and tests used by the desktop app when removing dead code.
- In GPUI code, keep a `Task` that owns state in that state, and log dropped failures with
  `crate::log_err!` or `error!` instead of silently discarding them.
- In tests, wait on conditions or explicit completion signals rather than fixed sleeps.
- Keep SQLite migration files append-only. Follow the nearest crate `AGENTS.md` for crate rules.
