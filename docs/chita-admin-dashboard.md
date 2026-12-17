# Chita Admin Dashboard

Chita Admin is a local-first Vue 3 + TypeScript application with a dark, green-accented interface inspired by modern database consoles. The CLI serves its built single-file frontend and repository APIs from an ephemeral loopback-only Axum server.

## Build the Admin UI

Build the Vue bundle before building the CLI so Cargo embeds the production interface:

```powershell
Set-Location apps\admin
npm ci
npm run build
Set-Location ..\..
cargo build -p chita-cli
```

Node is needed for this build step only, not to run the compiled CLI. A source build without `apps\admin\dist\index.html` still compiles, but the dashboard displays instructions to build the frontend.

## Launch

From inside an initialized Chita repository:

```powershell
chita --dashboard
```

The Admin requires a default Chita identity. Configure one before launch if needed:

```powershell
chita identity list
chita identity use <name>
```

The CLI unlocks this private identity from Chita's keystore (prompting for its passphrase, or reading `CHITA_KEYSTORE_PASS` for non-interactive use). It prints and opens a one-time session URL. The URL fragment is exchanged for an HttpOnly browser cookie; neither the private key nor passphrase is sent to the browser. Data APIs and live events require that session.

`chita identity use` records the default identity in the CLI configuration (`~/.chita/config.toml` for the global scope, `.chita/config.toml` for `--local`). The Admin resolves that value first and falls back to the identity copy stored in the repository, so selecting an identity with the CLI is enough to unlock the dashboard.

Or select a repository explicitly:

```powershell
chita --dashboard --repo "C:\work\todo-api"
```

The CLI starts a local server on `127.0.0.1` using an available port, prints its URL, and attempts to open the default browser. If the browser does not open, navigate to the printed URL. Stop the server with Ctrl+C.

## Available surfaces

- **Overview:** repository status, current branch, branches, and up to 20 recent commits.
- **Branches:** local branch references and their target commit.
- **Code:** committed file tree and bounded text previews; this does not expose uncommitted file contents.
- **Commits:** recent commit history, unified text diffs, changed-file status and line counts, plus historical tree/file navigation by commit.
- **Activity:** live snapshots of recent commits and peer counts, delivered over Server-Sent Events at five-second intervals. This is not a durable audit log.
- **Connected nodes:** actual peers observed by the private P2P swarm, with latest ping latency where available.
- **Pull requests:** pull requests stored for the current repository (`GET /api/pull-requests`, detalle en `GET /api/pull-requests/:id`). Se pueden crear desde la UI/CLI (`chita pr create`); la vista muestra solo registros reales en disco.
- **Pipelines and artifacts:** navigable roadmap surfaces, explicitly unavailable until their domain services and APIs exist. They contain no fabricated records or working-looking actions.

## Pull requests

Pull requests are managed by CLI and by the Admin UI:

```powershell
chita pr create --title "Add dashboard PR view" --source feat/dashboard-demo --target main --description "Optional body" --repo "C:\work\todo-api"
chita pr list --repo "C:\work\todo-api"
chita pr list --json --repo "C:\work\todo-api"
```

Each pull request is stored as a JSON document at `<repository>\.chita\pull-requests\<id>.json` (`id`, `title`, `description`, `source_branch`, `target_branch`, `status` `open|merged|closed`, `author`, `assignee`, `comments`, `approvals`, `merged_commit`, `merged_by`, timestamps). The author comes from the configured default identity (falling back to `user.name`). Creating a pull request validates that the title is not empty and that source and target branches differ.

The Admin UI (`/pull-requests`, `/pull-requests/:id`) supports: create form (source/target/assignee/description) with validation, filters (Todos/Abiertos/Mezclados/Cerrados), detail with comparison (ahead/behind, commits, file diffs), comments/timeline, assignee, approvals (confirmation modal), and merge.

**Merge (real, current limits):** the API merges only when the PR is open and `can_merge` is true. `fast-forward` moves the target ref; `merge_commit` creates a real 3-way tree-level merge commit with two parents when there are no conflicts. Conflicts block the merge (no textual conflict markers/auto-merge). On merge, the target ref is updated and the PR is recorded as `merged` (with `merged_by` and a timeline comment). If the target branch is currently checked out and the working tree is clean, the dashboard also syncs worktree/index to the merged commit; if the target branch is checked out but dirty, the merge is rejected before mutating refs. If the target branch is not checked out, only the ref/PR record is updated (worktree is not touched). There is no review-policy/required-approver enforcement, and no close/reopen API action.

Diff responses are bounded to 200 changed files, 256 KiB per file, and 2 MiB of rendered text. Binary and oversized content is called out rather than returned as a text diff. Concurrent overview requests share a serialized five-second cache to avoid rescanning the worktree for every tab or SSE client.

Manual refresh requests have an eight-second timeout. If the API does not respond, the dashboard stops the spinner, displays an error, and offers a retry. The live connection reports disconnects and warns if no snapshot arrives for ten seconds; it also retries automatically. This prevents a waiting indicator from being mistaken for a healthy request.

## Branches and checkout

The CLI now exposes real local branch/checkout operations (backed by repository refs/index/worktree):

```powershell
chita branch                         # list
chita branch create <name> [--from <rev>]
chita branch delete <name> [--force]
chita checkout <branch|commit> [--force]
```

`checkout` updates the working tree and index and moves `HEAD` (symbolic for a branch, detached for a commit). It refuses to overwrite local staged/unstaged changes unless `--force`. When switching, it removes tracked files that are not present in the target tree (untracked files are not touched).

## NetBird overlay

Node monitoring starts only when the repository has a valid private overlay listen address and at least one configured bootstrap peer. The already-unlocked default identity is reused for the mesh. Missing NetBird configuration or mesh errors are shown in the Nodes page while repository views remain usable. Configured addresses alone are never presented as connected nodes.

This dashboard does not host repositories, expose a public server, provide remote access, or add a relay. It uses the configured NetBird overlay and never returns private keys or raw `.chita` contents.

## Troubleshooting

- **Every `/api/*` request returns `404`:** confirm you are running the freshly built CLI (`cargo build -p chita-cli`, then start `target\x86_64-pc-windows-gnu\debug\chita.exe --dashboard`). A stale binary predates the `/api/session`, `/api/tree`, `/api/blob`, `/api/commits/:revision`, and `/api/events` routes. A static file server or `vite preview` also returns `404` for `/api/*` because it does not run the CLI; only `chita --dashboard` serves the APIs.
- **Every data request returns `401`:** the one-time launch token was already consumed (for example, the auto-opened browser exchanged it). Reopen the URL printed by the running server, or restart it to mint a new token.
- **`Decryption failed: incorrect passphrase or corrupted key file` on launch:** the passphrase does not match the keystore entry. On Windows, `set CHITA_KEYSTORE_PASS=secret && chita ...` stores the value **with a trailing space**; use `set "CHITA_KEYSTORE_PASS=secret"` on its own line instead.
