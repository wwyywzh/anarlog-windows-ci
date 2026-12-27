# sqlite-sync (CloudSync extension)

| Field      | Value                                                                                                             |
| ---------- | ----------------------------------------------------------------------------------------------------------------- |
| Upstream   | https://github.com/sqliteai/sqlite-sync                                                                           |
| Release    | 1.2.2, published November 6, 2026                                                                                 |
| Revision   | `cc07d35861e961d97e4554aa05abd406a5151553`                                                                        |
| License    | Apache License 2.0; the upstream `LICENSE` at that revision is copied to [LICENSE](LICENSE)                       |
| Copyright  | SQLite Cloud, Inc. (the `sqliteai` organization). Upstream has no `NOTICE` file and its sources carry no notices. |
| How used   | Unmodified binary, loaded as a SQLite extension. No upstream source is copied into this repository.              |
| Bundled in | Windows x86_64 desktop app                                                                                        |

Releases before 1.2.1 were under a modified Elastic License 2.0. Do not vendor one.

## Files

| Path                           | Release archive                      | SHA-256                                                            |
| ------------------------------ | ------------------------------------ | ------------------------------------------------------------------ |
| `windows/x86_64/cloudsync.dll` | `cloudsync-windows-x86_64-1.2.2.zip` | `2723f25060fa201f4b5d309274f59ebbffc7fc29325ea668abccd2690a090b93` |

`scripts/rebuild-windows.sh` builds the same revision from source; a release that rebuilds
replaces this file with its own build of that revision.

## Notices

- The desktop bundle ships `LICENSE` as `sqlite-sync-LICENSE.txt`
  (`apps/desktop/packaging/config/desktop.conf.json`).
