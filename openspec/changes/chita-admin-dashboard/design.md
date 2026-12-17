# Design: Chita Admin — GitHub-style local administration

## Technical Approach

Keep the current CLI entry point and Axum server, but replace the hand-written page with a Vue 3 + TypeScript + shadcn-vue app in `apps/admin`. Use a responsive dark console layout with green accents, Spanish labels, and real-data visualizations rather than copying a third-party screen pixel-for-pixel. Vite produces an embeddable production page for `chita-cli`; the CLI serves that page plus JSON/SSE endpoints from an ephemeral `127.0.0.1` listener. If the frontend has not been built, serve an explicit build-instructions fallback rather than silently presenting the old UI.

The backend reuses `Repository::status`, `Repository::log`, branch refs, and tree/object APIs. Overview and SSE requests share a mutex-protected five-second snapshot cache so refreshes and multiple browser tabs cannot trigger overlapping worktree scans. A Server-Sent Events endpoint sends cached repository and current peer snapshots. Dashboard startup unlocks the configured default identity via Chita's keystore; a one-time UUID in the URL fragment is exchanged for an HttpOnly, SameSite cookie. The private key and passphrase never enter the frontend or HTTP API. The identity is reused for optional `PrivateMesh` startup, which tracks actual connection/ping events.

Commit detail is served from actual commit/tree/blob objects. The API compares the commit tree with its first parent (or an empty tree for root commits), renders bounded unified text diffs, and reports file status and line counts. Binary, oversized, too-many-file, and too-large-tree cases are marked rather than returning unlimited diff payloads. The commit browser can pin the code view to the selected commit ID.

The interface includes working areas for overview, code/branches, commits, activity, and nodes. Refresh requests have a bounded timeout and visible retry/error state; the SSE client watches for stale snapshots. Pull requests, pipelines, and artifacts are visible as planned forge surfaces with explicit unavailable states until their real domain services and APIs exist. This is a staged route to a fuller Admin, not a claim of feature parity.

## Architecture Decisions

| Decision | Choice | Alternatives | Rationale |
|---|---|---|---|
| Frontend | Vue 3, TypeScript, Vite, Tailwind, shadcn-vue in `apps/admin` | Keep handwritten HTML or adopt React | Matches the requested UI stack while keeping a standard frontend workflow. |
| CLI asset packaging | Build an embeddable single-page output and copy it to Cargo `OUT_DIR`; fall back to a clear setup page when absent | Require Node at runtime or serve a separate web server | The CLI remains the user-facing entry point and can ship the UI without a runtime Node dependency. |
| HTTP server | Existing Axum service in `chita-cli` | A new hosted API service | Reuses the current local MVP and avoids implying remote access/authentication. |
| Network exposure | Ephemeral port on `127.0.0.1`, Chita identity unlock, one-time launch token, HttpOnly cookie | Configurable/public bind or browser-managed private key | Keeps key material in the CLI and protects local data APIs without a remote auth service. |
| Live updates | SSE snapshots backed by a serialized five-second overview cache | Per-client repository scans, browser polling, or a new durable event store | Prevents overlapping worktree scans while preserving bounded live updates without inventing persistence. |
| Peer state | Observe actual `PrivateMesh` swarm events when local identity and NetBird config exist | Render configured addresses as connected peers | Configured addresses are not evidence of live connections; the UI must reflect observed connection events only. |
| Commit detail | Parent-tree comparison with bounded unified text diff | Display only commit metadata or return unlimited file content | Enables useful Git-like inspection while protecting memory and the local service from huge diffs. |
| Forge scope | Stage UI surfaces; enable actions only where domain APIs exist | Fake data or imply GitHub parity | Prevents misleading workflows while defining the follow-on backend work. |

## Data Flow

    chita --dashboard [--repo PATH]
        ├─ resolve/open Repository and unlock default identity in Chita keystore
        ├─ create ephemeral session token and optionally start PrivateMesh using NetBird addresses
        └─ Axum (127.0.0.1:ephemeral)
            ├─ GET /             → embedded Vue Admin UI
            ├─ POST /api/auth/session → one-time token exchange, HttpOnly cookie
            ├─ GET /api/overview → cached repository status, branches, recent commits
            ├─ GET /api/nodes    → observed peer/network state
            ├─ GET /api/commits/:id → parent comparison, bounded file diffs
            └─ GET /api/events   → authenticated SSE snapshots

The Vue app renders server data as text. Unsupported forge sections show explicit status and do not send fake mutations.

## File Changes

| File | Action | Description |
|---|---|---|
| `apps/admin/` | Create | Vue + TypeScript + Vite + shadcn-vue app and production build |
| `crates/chita-cli/build.rs` | Create | Embed built Admin HTML or emit an explicit fallback |
| `crates/chita-cli/Cargo.toml` | Modify | Add build-time/frontend packaging support only if required |
| `crates/chita-cli/src/dashboard.rs` | Modify | Serve UI, overview, node snapshots, SSE, and optional mesh task |
| `crates/chita-cli/src/dashboard.html` | Modify | Build-missing fallback |
| `crates/chita-cli/src/handlers/network.rs` | Modify | Reuse identity conversion/passphrase helpers if needed |
| `crates/chita-p2p/src/mesh.rs` | Modify if needed | Make actual swarm events available to the dashboard |
| `docs/chita-admin-dashboard.md` | Modify | Frontend build, live data, supported areas, and limits |
| `README.md` | Modify | Clarify the Admin stack and phase scope |
| `openspec/changes/chita-admin-dashboard/` | Modify | Updated proposal, requirements, and phased tasks |

## Interfaces / Contracts

`GET /api/overview` returns repository name, staged/unstaged/untracked status, branches, current branch, and up to 20 commit summaries from a shared cache. `GET /api/commits/:id` returns commit/parent metadata and at most 200 file changes / 2 MiB of text diff, with per-file content capped at 256 KiB. `/api/tree` and `/api/blob` accept the selected commit revision. All data routes and SSE require the exchanged session cookie; `POST /api/auth/session` is the only unauthenticated API and validates the one-time launch token. Read failures return explicit non-success HTTP responses; private keys and raw `.chita` contents are never returned.

If a network identity or valid private overlay is unavailable, the dashboard still starts and exposes that condition in its node status. An error starting the mesh is logged and included in that status, not converted into a successful connected state.

## Testing Strategy

| Layer | What to Test | Approach |
|---|---|---|
| Frontend | Build, navigation, loading/error/empty states, timeout/retry, and live event handling | Vite build and browser smoke tests with a stalled API |
| Router | UI, session exchange, protected overview/nodes/tree/blob/commit/SSE routes | Axum `Router` with Tower `oneshot` |
| Live data | Updated repository snapshot and actual peer events | Temporary repository and controlled mesh/event state |
| Commit detail | Parent diff, file changes, binary handling, response bounds, historical tree lookup | Temporary multi-commit repository with text and binary files |
| Auth and resilience | Token exchange, unauthorized requests, concurrent overview/SSE reads | Tower requests with test token and concurrent `oneshot` requests |
| Safety | Loopback binding and markup in commit messages | Assert listener IP; verify Vue-safe interpolation and literal display |
| CLI | Dashboard flags and unchanged normal commands | Existing Clap/CLI tests |
| Integration | Embedded UI and Rust CLI build | Build frontend, then `cargo check/build -p chita-cli` and smoke-test routes |

## Migration / Rollout

No repository migration. Build the frontend before building a release CLI so its Vue output is embedded; source-only Cargo builds remain possible and show an actionable fallback. The listener remains loopback-only. Remote/multi-user access and full PR/pipeline/artifact workflows require later authentication and domain/API phases.

## Open Questions

- The source of a durable cross-feature activity log remains open; this slice streams current repository and mesh snapshots, not a persisted audit log.
- PR, pipeline, and artifact API contracts must be designed with their respective domain implementations before enabling UI actions.
