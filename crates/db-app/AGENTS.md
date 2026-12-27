# `db-app`

## Use This Crate For

- The desktop app-owned SQLite schema and migration manifest (`APP_MIGRATION_STEPS`).
- Thin SQL row/upsert types and CRUD helpers for app tables.

## Put Changes Elsewhere When

- Pool opening, pragmas, SQLite hooks, or CloudSync runtime wiring belong in `db-core`.
- Migration execution semantics belong in `db-migrate`.
- One-shot transport or live-query transport belongs in `db-execute` or `apps/desktop/runtime`.
- Reactive invalidation logic belongs in `db-reactive`.

## Hard Rules

- Treat migration ids and shipped SQL as append-only. Add a new step instead of mutating an
  existing one.
- Keep new steps downgrade-safe so older builds can still open a database migrated by a newer
  build. A `-- breaking` step raises the compat floor.
- Migration scope is explicit. If DDL touches an enabled CloudSync table, declare
  `CloudsyncAlter`; never rely on SQL text inspection.
- If a table may ever be synced, make the original DDL CloudSync-safe: one `TEXT NOT NULL`
  primary key and defaults on every non-PK `NOT NULL` column.
- `cloudsync_table_registry()` is policy, not discovery.
- JSON-shaped fields stay as opaque `TEXT`. Parsing and legacy-shape normalization belong in
  adapters, not this crate.
- Keep helper behavior stable: upserts preserve `created_at`, bump `updated_at`, and list
  queries stay deterministic.
- `insert_*_if_missing` is import-only. Normal write paths should use the upsert helpers.
