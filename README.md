# Chita

A distributed version control platform — P2P, offline-first, AI-assisted.

## Overview

Chita reimagines version control for the distributed, AI-enabled era. Built on Rust and libp2p, it provides:

- **P2P-first**: No central server required; works offline and syncs when online
- **Offline-first**: Full history and operations available without network
- **AI-assisted**: Integrated AI for code review, commit messages, conflict resolution
- **Git-compatible**: Familiar concepts (commits, branches, merges) with modern improvements
- **Extensible**: Plugin architecture for custom workflows

## Architecture

```
chita/
├── apps/
│   ├── admin/          # Vue Admin dashboard (Vite + shadcn-vue)
│   └── docs/           # Documentation site
├── crates/
│   ├── chita-cli/           # Main CLI entry point
│   ├── chita-core/          # Core types, traits, utilities
│   ├── chita-repository/    # Repository, commits, branches, refs
│   ├── chita-object-store/  # Content-addressable storage (fs + RocksDB)
│   ├── chita-identity/      # Ed25519 keys, DIDs, signatures
│   ├── chita-p2p/           # libp2p networking (QUIC, Kademlia, GossipSub)
│   ├── chita-protocol/      # Wire protocol, CBOR/MessagePack serialization
│   ├── chita-events/        # Event sourcing, projections
│   ├── chita-collaboration/ # Real-time editing, CRDTs, presence
│   ├── chita-issues/        # Issue tracking
│   ├── chita-pr/            # Pull requests, reviews
│   ├── chita-pipeline/      # CI/CD pipeline definitions
│   ├── chita-runner/        # Docker-based runner isolation
│   ├── chita-ai/            # AI provider abstraction
│   ├── chita-agent/         # Autonomous agents
│   ├── chita-security/      # Capabilities, policies, sandboxing
│   ├── chita-api/           # HTTP/WS/SSE API (Axum)
│   ├── chita-admin/         # Admin components
│   └── chita-storage/       # Storage abstraction layer
├── packages/
│   ├── protocol/     # Protocol definitions (shared)
│   └── sdk/          # Client SDKs
├── docker/           # Docker images & compose
├── tests/            # Integration, P2P, replication, AI, pipeline tests
└── docs/             # Documentation
```

## Quick Start

```powershell
# Build the Admin frontend and CLI (required to embed the dashboard UI)
Set-Location apps\admin
npm ci
npm run build
Set-Location ..\..
cargo build -p chita-cli

# Initialize a repository in the current directory
mkdir todo-api
cd todo-api
chita init
chita config set user.name "Your Name" --local
chita config set user.email "you@example.com" --local

# Stage and commit project files
chita add README.md
chita status
chita commit -m "Initial commit"
chita log --oneline

# Open the local Admin dashboard
chita --dashboard
```

See the [Chita Admin dashboard guide](docs/chita-admin-dashboard.md) for frontend build requirements, live updates, connected-node behavior, and current feature limits.

## Development

### Prerequisites

- Rust 1.75+ (via rustup)
- Node.js and npm (to build the Admin frontend)
- Docker (for runner integration tests)
- protoc (for protobuf, if needed)

### Building the CLI with the Admin UI

Build the Vue bundle before building the CLI. This embeds the single-file UI into the binary; Node is not required at runtime.

```powershell
Set-Location apps\admin
npm ci
npm run build
Set-Location ..\..
cargo build -p chita-cli
```

### Building

```bash
# Build all Rust crates
cargo build --workspace

# Run tests
cargo test --workspace
```

To run `chita --dashboard` from a source build, build the Admin UI first as shown above. A Rust build without that bundle remains valid but serves the frontend build-instructions page.

```bash
# Check formatting
cargo fmt --all -- --check

# Run clippy
cargo clippy --workspace -- -D warnings
```

### Project Structure

This is a Cargo workspace with 19 crates organized by domain:

| Crate | Purpose |
|-------|---------|
| `chita-cli` | Main CLI binary |
| `chita-core` | Shared types & traits |
| `chita-repository` | Repository operations |
| `chita-object-store` | Object storage (fs + RocksDB) |
| `chita-identity` | Cryptographic identity |
| `chita-p2p` | libp2p networking |
| `chita-protocol` | Wire protocol & serialization |
| `chita-events` | Event sourcing |
| `chita-collaboration` | Real-time collaboration |
| `chita-issues` | Issue tracking |
| `chita-pr` | Pull requests |
| `chita-pipeline` | CI/CD pipelines |
| `chita-runner` | Docker runner isolation |
| `chita-ai` | AI provider abstraction |
| `chita-agent` | Autonomous agents |
| `chita-security` | Security policies |
| `chita-api` | HTTP/WS/SSE API |
| `chita-admin` | Admin interface |
| `chita-storage` | Storage abstraction |

## Technology Stack

- **Language**: Rust 2021 edition
- **Async Runtime**: Tokio
- **P2P**: rust-libp2p (QUIC, TCP, Noise, Kademlia, GossipSub, Relay, AutoNAT)
- **Hashing**: BLAKE3
- **Identity**: Ed25519 (ed25519-dalek)
- **Storage**: SQLite (metadata) + Filesystem/RocksDB (objects)
- **Serialization**: CBOR, MessagePack, JSON
- **API**: Axum (HTTP, WebSocket, SSE)
- **Admin UI**: Vue 3 + TypeScript + Vite + Tailwind + shadcn-vue
- **AI**: Provider abstraction (OpenAI, Anthropic, Ollama, vLLM, local)
- **CI**: Docker runner isolation
- **Observability**: OpenTelemetry + Prometheus

## Private Network MVP

CHITA's private-network MVP uses a self-hosted NetBird overlay, with NetBird Relay providing fallback connectivity instead of a CHITA-owned public relay. The CLI's `chita network connect` command checks transport reachability and ping only; it does not sync repository data. See the [NetBird private mesh runbook](docs/netbird-private-mesh.md) for enrollment and validation. NetBird membership alone does not grant repository access.

## License

MIT OR Apache-2.0