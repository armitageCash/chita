# Proposal: Chita Admin — GitHub-style local administration

## Intent

Evolve the `--dashboard` MVP into Chita's local-first Admin application: a Vue 3 + shadcn-vue interface for repository work, live activity, connected NetBird-overlay nodes, and the broader forge surfaces users expect from GitHub.

## Scope

### In Scope
- Replace the embedded hand-written page with a Vue 3, TypeScript, shadcn-vue application under `apps/admin`.
- Keep `chita --dashboard [--repo PATH]` as the entry point and serve the production UI through the existing loopback-only Axum server.
- Provide repository overview, working-tree status, branches, recent commits, live activity, and connected-node status backed by real repository and P2P state.
- Add navigable UI surfaces for code, pull requests, pipelines, and artifacts. Clearly identify capabilities whose domain APIs do not exist yet; never fabricate data or imply that unavailable actions work.
- Define implementation phases for the eventual full GitHub-like experience, including backend/API work for pull requests, pipeline runs, and artifacts.
- Preserve safe rendering, empty states, actionable errors, and explicit loopback-only exposure.

### Out of Scope for this implementation slice
- Public hosting, multi-user authentication, remote administration, and multi-repository workspaces.
- Claiming feature parity with GitHub before Chita has the corresponding domain models, storage, and APIs.
- Implementing a custom relay; private connectivity continues to use the configured NetBird overlay.

## Capabilities

### New Capabilities
- `chita-admin-dashboard`: Local browser Admin with real repository data, live activity, peer status, and a staged forge UI.

### Modified Capabilities
- `chita-cli`: Serve the built Admin UI and its APIs from the existing dashboard command.

## Approach

Build a single-page Vue application using Vite and shadcn-vue, then package its production HTML with the CLI so `chita --dashboard` remains one command. Keep the listener on `127.0.0.1`. Expose existing repository status, branch and commit data; stream refreshed snapshots to the browser with Server-Sent Events. Start the private P2P mesh only when the repository has a usable identity and NetBird overlay configuration, and report connection state from actual swarm events. Treat PR, pipeline, and artifact screens as planned capability surfaces until real services exist. Deliver the interface and live local data first, then implement the domain/API phases independently.

## Affected Areas

| Area | Impact | Description |
|---|---|---|
| `apps/admin/` | New | Vue, TypeScript, Vite, Tailwind, and shadcn-vue application |
| `crates/chita-cli/src/dashboard.rs` | Modified | Serve UI assets, repository endpoints, SSE, and live mesh status |
| `crates/chita-cli/src/dashboard.html` | Retired | Replaced by the Vue application |
| `crates/chita-p2p/src/mesh.rs` | Modified if needed | Expose real swarm events to the Admin service |
| `docs/chita-admin-dashboard.md` | Modified | Build, launch, supported features, and limitations |
| `openspec/changes/chita-admin-dashboard/` | Modified | Updated specs, design, and phased implementation tasks |

## Risks

| Risk | Likelihood | Mitigation |
|---|---|---|
| Production UI is missing from a CLI build | Medium | Define and verify an explicit frontend build/package step; keep a useful fallback page for source builds without generated assets |
| P2P setup blocks or prevents Admin startup | Medium | Keep mesh initialization optional; surface configuration, identity, and connection failures visibly while repository UI remains available |
| A status stream is mistaken for a durable event log | Medium | Label the current live activity source and add durable domain events only with the relevant backend work |
| UI suggests unfinished forge features are functional | High | Use clear unavailable states and keep actions disabled until backed by real APIs |
| Local listener is exposed externally | Low | Continue explicit loopback binding and test it |

## Rollback Plan

Restore the embedded dashboard page and remove the Vue asset integration and new live endpoints. Existing repository, identity, and NetBird data remain unchanged.

## Dependencies

- Existing `chita-repository` status, refs, commit, and tree APIs.
- Existing `chita-p2p::PrivateMesh` and configured NetBird overlay.
- Vue 3, Vite, TypeScript, Tailwind CSS, and shadcn-vue frontend dependencies.

## Success Criteria

- [ ] `chita --dashboard` serves the Vue/shadcn-vue Admin UI and remains loopback-only.
- [ ] Overview, branches, commits, working-tree status, recent activity, and connected peers are sourced from real Chita state.
- [ ] Activity and peer changes reach an open dashboard over a live stream without manual reload.
- [ ] Code, PR, pipeline, and artifact surfaces are discoverable; unsupported capabilities are explicitly unavailable rather than mocked.
- [ ] The CLI and workspace still build when the frontend bundle is present, and provide an actionable fallback when it is absent.
- [ ] Docs distinguish the implemented local Admin slice from the remaining GitHub-like backend phases.
