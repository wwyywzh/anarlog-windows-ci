# Char meeting automation (chat notice, shared Accessibility helpers)

| Field     | Value                                                                                                                                                 |
| --------- | ----------------------------------------------------------------------------------------------------------------------------------------------------- |
| Upstream  | Char (`fastrepl/char`), read from a frozen export, not a checkout                                                                                     |
| Revision  | `d4608723d8ac328ab91091803a08c4585a0dc244`, which contains the reviewed notices branch head `729e5ed21f6cad56292b7c5bcee64d571dfc777d`               |
| License   | GNU General Public License v3.0 or later (upstream `LICENSE`)                                                                                         |
| Copyright | "Char Copyright (C) 2023-present Fastrepl, Inc."                                                                                                      |
| How used  | Windows-native detection code copied and modified for Anarlog crate versions, names, and exact-process targeting. Non-Windows ports were removed.     |
| Status    | On 2026-11-19, Fastrepl authorized distribution of its Char code ported here under Anarlog's MIT license.                                             |

## Retained files

- `src/meeting_automation/mod.rs`, `src/meeting_camera/mod.rs`, `src/meeting_chat/mod.rs`,
  `src/meeting_notice/`: Anarlog's shared meeting claim/notice logic adapted from Char's
  `meeting_chat` and native-meeting automation behavior.
- `src/meeting_ax/`: shared meeting accessibility types, call-context analysis, platform
  detection helpers, and tests.
- `src/meeting_ax/windows.rs`, `src/list/windows.rs`, `src/mic/windows.rs`: Windows-native
  UI Automation, audio-session, and microphone detection paths.

The durable claim, cancellation registry and dispatch rules in `crates/db-app/src/meeting_notice_ops.rs`
use Char's `meeting-chat-notice.ts`, `chat-notice-ledger.ts`, `chat-notice-host.ts`, and
`crates/desktop-napi/src/meeting_chat.rs` as behavior references, rewritten in Rust for Anarlog's
SQLite store and Windows lifecycle.
