# Tasks: Chita Admin — GitHub-style local administration

## Phase 1: CLI and HTTP Foundation (complete)

- [x] 1.1 Add Axum and router-test dependencies to `crates/chita-cli/Cargo.toml`.
- [x] 1.2 Add `--dashboard [--repo PATH]` parsing/dispatch and tests in `crates/chita-cli/src/cli.rs` and `src/lib.rs`.
- [x] 1.3 Serve repository status and up to 20 commits from loopback Axum routes in `crates/chita-cli/src/dashboard.rs`.
- [x] 1.4 Add the original embedded page, browser launch, guide, and baseline router tests.

## Phase 2: Vue Admin Foundation (complete)

- [x] 2.1 Scaffold Vue 3 + TypeScript + Vite in `apps/admin`; configure Tailwind and local shadcn-vue-style components.
- [x] 2.2 Build responsive GitHub-style navigation, overview, activity, nodes, code, PR, pipeline, and artifact screens.
- [x] 2.3 Configure a single-page production build and add `crates/chita-cli/build.rs` to embed it or a clear build fallback.
- [x] 2.4 Connect overview/branch/commit data to real Chita API responses; verify frontend build and backend route tests.

## Phase 3: Live Repository and Peer State (complete)

- [x] 3.1 Extend `crates/chita-cli/src/dashboard.rs` with branch and node DTOs, repository routes, and SSE snapshot streaming.
- [x] 3.2 Start `PrivateMesh` only with configured identity and valid NetBird addresses; publish actual connection and ping events.
- [x] 3.3 Test SSE snapshots, empty branches, missing identity, invalid mesh configuration, loopback binding, and safe rendering of repository text.

## Phase 4: Integration and Documentation

- [x] 4.1 Serve the built Vue UI from `chita --dashboard` and preserve existing CLI behavior.
- [x] 4.2 Update `docs/chita-admin-dashboard.md` and `README.md` with build, realtime, nodes, and honest capability limits.
- [x] 4.3 Run frontend build/typecheck, targeted CLI/repository tests, `cargo check/build -p chita-cli`, and HTTP smoke tests.

## Phase 5: Forge Backend Roadmap

- [~] 5.1 Design issue/PR/review/merge models and APIs in `crates/chita-pr` before enabling PR actions. (MVP+ landed; see Phase 8: file-based PR store/model, create/list/detail/comment/assignee/approve/merge APIs+UI, FF+3-way tree merge with worktree sync when target checked out. Still open: issue model, review policy/required approvers, close/reopen, durable SQLite storage, richer merge/conflict UX.)
- [ ] 5.2 Design pipeline execution, run status, logs, and artifacts APIs in `crates/chita-pipeline`.
- [ ] 5.3 Add durable activity events and multi-repository/workspace APIs before claiming broader GitHub parity.

## Phase 6: Refresh Resilience and Console Redesign (complete)

- [x] 6.1 Bound `apps/admin/src/lib/api.ts` requests to eight seconds and expose errors, loading completion, and retry behavior in `src/stores/dashboard.ts`.
- [x] 6.2 Prevent SSE catch-up bursts in `crates/chita-cli/src/dashboard.rs` and surface stale-stream state after ten seconds.
- [x] 6.3 Apply the responsive dark console style, Spanish navigation, actual commit activity chart, branch view, and repository search across `apps/admin/src/`.
- [x] 6.4 Verify stalled-request timeout/recovery in the browser, frontend build, CLI build, and dashboard route tests.

## Phase 7: Identity Sessions, Commit Diffs, and Crash Hardening

- [x] 7.1 Require the default Chita identity to unlock before Admin startup; exchange the one-time launch fragment for an HttpOnly session cookie and protect data/SSE routes.
- [x] 7.2 Cache and serialize overview refreshes across API and SSE callers; align live snapshots to a five-second cadence and test concurrent requests.
- [x] 7.3 Align `Commit::id()` with the content-addressed object ID so commit links resolve; add a bounded parent-tree diff API with text/binary handling and tests.
- [x] 7.4 Add commit detail navigation, historical tree/file browsing, accessible interactive chart tooltips, and document the new identity and refresh behavior.
- [x] 7.5 Run full Admin build and CLI tests, then smoke-test auth exchange, commit diff, historical tree, refresh, and navigation end to end. Verified against a rebuilt `chita-cli`: `POST /api/auth/session` (200), `/api/session`, `/api/overview`, `/api/nodes`, `/api/tree`, `/api/blob`, `/api/commits/:revision` (200 with real data), `/api/events` (200 `text/event-stream`, `event: snapshot`), plus legitimate 404s for missing files/commits; `cargo test -p chita-cli --lib` 136 passed.

## Phase 8: PR merge flow + branch/checkout CLI (MVP, verified)

- [x] 8.1 PR model/store extended (`chita-pr`): comments, approvals, assignee, `merged_by`, `mark_merged` with timeline comment; JSON file persistence in `.chita/pull-requests/`.
- [x] 8.2 Dashboard PR API: list/create/detail+comparison, comments, assignee, approve, merge, logout. Merge supports `fast_forward` (move ref) and real 3-way tree-level merge commit (2 parents) when no conflicts; conflicts block merge.
- [x] 8.3 Merge sync (item 2): when target branch is checked out and worktree is clean, dashboard merge syncs worktree/index after ref update (`repo.checkout`); if checked out but dirty, merge is rejected before mutating refs. Verified e2e: FF merge + 3-way merge (API) both synced worktree/index and left status clean.
- [x] 8.4 Admin UI: PR form (validation, custom Select, assignee), detail (diff/commits/discussion, approvals modal, merge), filters (Todos/Abiertos/Mezclados/Cerrados), `chita://` repo identifier / clone-new-repo command flow, user menu logout.
- [x] 8.5 Branch/checkout CLI (item 1): `chita branch list/create/delete` and `chita checkout <target> [--force]` wired to real repo APIs (`refs.rs`/`checkout.rs`); checkout removes tracked files absent in target tree. Verified with real CLI smoke (create/list/delete/checkout, clean status, no orphan tracked file).

**Remaining limits (honest):** tree-level merge only (no textual conflict markers/auto-merge); no review policy/required approvers; no close/reopen action; no `chita clone`/transport (`chita://` is identifier); merge does not sync when target not checked out (by design); `merge.rs` legacy module remains unwired.
