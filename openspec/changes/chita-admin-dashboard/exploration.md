## Exploration: Chita Admin — GitHub-style local administration

### Current State
The CLI already provides a loopback-only `chita --dashboard [--repo PATH]` MVP backed by repository status and commit history. `apps/admin` was empty; it now hosts the Vue frontend. The active workspace includes a private NetBird-overlay `PrivateMesh` with connection and ping events, but no Admin event service. PR, pipeline, and artifact crates/services remain placeholders and are not active workspace members.

### Affected Areas
- `apps/admin/` — Vue 3 + TypeScript + Vite + Tailwind/shadcn-vue Admin.
- `crates/chita-cli/src/dashboard.rs` — overview, tree/blob previews, SSE snapshots, and observed mesh state.
- `crates/chita-cli/build.rs` — embed the generated frontend or provide a build-instructions fallback.
- `crates/chita-cli/src/handlers/network.rs` — reuse private identity unlock/key conversion.
- `crates/chita-repository/src/repository.rs` — make blob preview usable from an Axum handler without retaining a borrowed iterator across async I/O.
- `docs/chita-admin-dashboard.md`, `README.md`, and this OpenSpec change.

### Product Boundary
The first useful release is local-first and single-repository. Overview, code browser, branches, commits, activity snapshots, and connected nodes can use existing storage and NetBird mesh data. A GitHub-like navigation can expose PR, pipelines, and artifacts, but real records or actions must wait for the missing domain APIs. The live feed is a two-second snapshot of current state, not a persisted audit log.

### Decisions
1. Keep the existing CLI/Axum server and bind only to `127.0.0.1`.
2. Use Vue 3, TypeScript, Vite, Tailwind, and shadcn-vue component conventions; embed the single-file production output so Node is not needed at runtime.
3. Use SSE for live repository and node snapshots; display peers only when observed by the P2P swarm.
4. Start the mesh only when a valid private overlay and default identity are configured; mesh errors remain visible while repository pages remain available.
5. Plan PR/review, pipelines/logs/artifacts, durable activity, auth, and workspace administration as follow-on phases rather than fake them.

### Risks
- The Admin bundle must be built before a release CLI so `build.rs` embeds the Vue UI instead of the actionable fallback.
- Unlocking a configured network identity may prompt for its passphrase; non-interactive launch can use `CHITA_KEYSTORE_PASS`.
- Snapshot activity is transient and bounded, not an audit/event history.
- Unimplemented forge pages must remain explicit and non-interactive.

### Ready for Implementation
Yes — complete the local Vue UI, data routes, SSE stream, optional NetBird node tracking, build integration, and documentation; retain backend-dependent forge work as explicit future phases.
