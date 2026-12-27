# `desktop-gpui`

Conventions for state and async work in the native Windows desktop app. Commands and CI checks
are in the root `AGENTS.md`.

## State and async work

- A GPUI `Task` that serves a piece of state lives in that state's field or enum variant, so
  replacing or dropping the state cancels the work. Detach only work that must outlive its view.
- Do not drop a fallible call or detached `Task<Result<_>>` with `let _ =` without logging the
  failure. Use `error!` for user-visible failures such as lost audio, lost transcript text, or a
  failed save, and `crate::log_err!` for other dropped results.
- Store what a worker reports and filter by phase or mode when rendering. A projection that
  drops data while capture is starting loses it for good.
- Keep the app Windows-only: no macOS/Linux/mobile/web branches or fallbacks.

## Tests

- Wait on a condition or an explicit completion signal, never on a fixed number of sleeps or
  loop rounds. The database, sync and capture run on tokio threads that `run_until_parked`
  doesn't drain.
