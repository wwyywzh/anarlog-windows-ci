# CloudSync sqlite-sync extension

Only the Windows x86_64 binary is vendored in `vendor/cloudsync/windows/x86_64/cloudsync.dll`.
Rebuild it with `scripts/rebuild-windows.sh` from an x86_64 MSYS2 UCRT64 shell.

Release: https://github.com/sqliteai/sqlite-sync/releases/tag/1.2.2

Upstream API docs: https://docs.sqlitecloud.io/docs/sqlite-sync-introduction

Keep `vendor/cloudsync/LICENSE` and bundle it as `sqlite-sync-LICENSE.txt` (see
`apps/desktop/packaging/config/desktop.conf.json`).
