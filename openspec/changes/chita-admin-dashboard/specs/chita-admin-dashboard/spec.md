# Chita Admin Dashboard Specification

## Purpose

Provide a local-first browser Admin for Chita, backed by actual repository and NetBird-overlay state. The responsive Vue/shadcn-vue interface uses a dark, green-accented visual language inspired by modern developer consoles; unsupported backend features remain clearly unavailable.

## Requirements

### Requirement: Vue Admin application

The Admin MUST be implemented as a Vue 3 + TypeScript application using shadcn-vue components. The CLI MUST serve the production application without requiring Node.js at runtime. If the production bundle is absent during a source build, the page MUST explain how to build it.

#### Scenario: Serve the built Admin

- GIVEN a production frontend bundle is available at CLI build time
- WHEN the user launches `chita --dashboard`
- THEN the browser receives the Vue Admin application from the local CLI server
- AND the CLI does not start a separate frontend runtime

#### Scenario: Bundle is missing

- GIVEN the production frontend bundle is absent at CLI build time
- WHEN the dashboard page is opened
- THEN it shows actionable frontend build instructions rather than an outdated or success-shaped placeholder

### Requirement: Local dashboard availability

The dashboard MUST provide the current or explicitly selected repository and MUST bind only to loopback.

#### Scenario: Launch for the current repository

- GIVEN the user is in an initialized Chita repository
- WHEN the user launches the dashboard
- THEN the browser view shows that repository's overview
- AND the listener is reachable only from the local machine

#### Scenario: Select a repository explicitly

- GIVEN a valid repository path
- WHEN the user launches the dashboard with that path
- THEN the dashboard uses that repository rather than the current working directory

#### Scenario: No repository is available

- GIVEN the current directory and its parents contain no Chita repository
- WHEN the user launches the dashboard without an explicit repository
- THEN the command returns an actionable repository-not-found error

### Requirement: Chita identity-backed dashboard session

The CLI MUST unlock the repository's configured default Chita identity before starting the Admin. The browser MUST exchange a one-time launch token for an HttpOnly, SameSite session cookie; private key material MUST remain in the CLI and MUST NOT be sent to the browser. Data APIs and SSE MUST reject requests without that session.

#### Scenario: Launch with a configured identity

- GIVEN a default identity exists in the Chita keystore
- WHEN the user launches the Admin and unlocks that identity
- THEN the CLI opens a one-time session URL
- AND the browser exchanges its fragment token for a protected session
- AND the UI identifies the unlocked Chita identity

#### Scenario: Identity is missing or cannot be unlocked

- GIVEN no default identity is configured or its passphrase is invalid
- WHEN the user launches the Admin
- THEN the CLI returns an actionable identity/keystore error before starting the server

#### Scenario: API request has no session

- GIVEN a browser or local client has not exchanged the launch token
- WHEN it requests repository data or the live event stream
- THEN the server returns HTTP 401 without exposing repository data

### Requirement: Repository and branch overview

The dashboard MUST display current working-tree status, current branch, available branches, and a bounded list of recent commits from repository APIs. It MUST handle unborn repositories and empty history without failing.

#### Scenario: Show status, branches, and commits

- GIVEN a repository with staged, unstaged, untracked changes, branches, and commit history
- WHEN the overview loads
- THEN it shows those values using actual repository data

#### Scenario: Empty repository

- GIVEN an initialized repository with no commits
- WHEN the overview loads
- THEN it shows empty-history and no-branch states and remains usable

### Requirement: Live activity stream

The dashboard MUST provide live overview snapshots over Server-Sent Events, refreshing repository data no less frequently than once every five seconds while connected. Concurrent overview and SSE requests MUST share a serialized, short-lived repository snapshot rather than independently rescanning the worktree. The activity view MUST use real commit and mesh data and MUST NOT label transient snapshots as a durable audit log.

#### Scenario: Repository activity changes

- GIVEN the dashboard is open and the repository changes
- WHEN the next live snapshot is emitted
- THEN the open UI updates its overview and activity without a manual page reload

#### Scenario: Concurrent refresh and SSE snapshots

- GIVEN multiple dashboard clients or a manual refresh overlap
- WHEN overview data is needed within the snapshot cache window
- THEN the server performs at most one repository scan and returns the shared result

#### Scenario: SSE client disconnects

- GIVEN an SSE client disconnects or the stream ends
- WHEN the dashboard remains open
- THEN the UI reports the disconnected state and attempts to reconnect

### Requirement: Refresh failures are bounded and visible

Manual JSON requests MUST time out after eight seconds, stop the loading state, and show an actionable error with a retry control. The live stream MUST expose disconnects, report when no snapshot arrives for ten seconds, and avoid burst catch-up refreshes after a slow snapshot.

#### Scenario: Repository request stops responding

- GIVEN a manual refresh request does not complete
- WHEN eight seconds elapse
- THEN the loading indicator stops
- AND the Admin shows a timeout message and retry action

#### Scenario: Live stream stops delivering snapshots

- GIVEN the SSE connection is open but no snapshots arrive
- WHEN ten seconds elapse
- THEN the Admin reports stale live data and offers reconnection

### Requirement: Connected nodes reflect observed mesh state

The dashboard MUST show connected peers only after observing actual `PrivateMesh` connection events. Configured addresses MUST NOT be presented as connected peers. Missing NetBird configuration or mesh errors MUST be visible while leaving repository views usable. The default identity is required for dashboard authentication.

#### Scenario: NetBird mesh is configured

- GIVEN a default identity and valid private overlay connectivity are configured
- WHEN the dashboard starts and swarm connections change
- THEN the nodes view shows observed connected peers and their latest ping status

#### Scenario: NetBird mesh is unavailable

- GIVEN no valid private overlay or a mesh startup error
- WHEN the dashboard starts
- THEN repository pages remain available and the nodes view explains the network state

### Requirement: GitHub-like feature surfaces are honest

The Admin MUST provide navigable surfaces for repository code, commits, activity, nodes, pull requests, pipelines, and artifacts. A workflow MUST be enabled only when backed by a real domain API; unsupported sections MUST state what is missing and MUST NOT show fabricated data or functional-looking actions.

#### Scenario: Open an unsupported forge section

- GIVEN PR, pipeline, or artifact services are not implemented
- WHEN the user opens that section
- THEN the UI identifies the capability as unavailable and presents no fake records or mutations

### Requirement: Commit detail and historical file browsing

The Admin MUST expose a commit detail view with parent information, changed-file status, text diffs, and insertion/deletion counts. Binary and oversized diffs MUST be identified and bounded. Users MUST be able to browse the committed tree and preview files at the selected commit revision, including a deleted file from its parent revision.

#### Scenario: Inspect a text commit

- GIVEN a commit changes, adds, or deletes text files
- WHEN the user opens that commit from history
- THEN the Admin shows the relevant unified diffs and accurate added/deleted line counts
- AND selecting a file opens the tree/blob at the commit (or parent for a deleted file)

#### Scenario: Inspect a binary or oversized file

- GIVEN a commit contains binary or oversized file content
- WHEN the user opens its diff
- THEN the Admin shows a clear bounded-content notice instead of returning an unbounded diff

#### Scenario: Browse files at a historical commit

- GIVEN the user opened a commit detail view
- WHEN the user selects its tree or a changed file
- THEN the code browser remains pinned to that commit revision and supports directory navigation

### Requirement: Responsive console-style navigation

The Admin MUST provide responsive Spanish navigation for the implemented repository, commit, branch, activity, and node views. Search MUST filter available repository data, and summary charts MUST be derived from actual bounded commit history. Unsupported create, PR, pipeline, artifact, and network operations MUST remain disabled or clearly unavailable instead of using fabricated values.

#### Scenario: Search repository content

- GIVEN commits, branch references, or committed file entries are loaded
- WHEN the user enters a search term
- THEN the corresponding available lists are filtered without inventing results

### Requirement: Safe rendering

Repository-controlled text MUST be rendered as text and MUST NOT execute as HTML or script.

#### Scenario: Commit message contains markup

- GIVEN a commit message contains HTML or script-like text
- WHEN it is shown in the Admin
- THEN it is displayed literally and does not execute
