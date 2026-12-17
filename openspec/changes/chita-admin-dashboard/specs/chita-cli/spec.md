# Delta for chita-cli

## ADDED Requirements

### Requirement: Launch local admin dashboard

The CLI MUST provide `chita --dashboard [--repo PATH]` to launch the local Chita Admin dashboard without requiring a repository subcommand. When `--repo` is omitted, the CLI MUST discover the repository from the current directory. The server MUST bind only to loopback and serve the embedded Vue Admin UI and its repository APIs. If the frontend bundle is missing at build time, the page MUST explain how to build it. Existing commands MUST retain their current behavior when the flag is absent.

#### Scenario: Launch dashboard from a repository

- GIVEN the user is in an initialized repository
- WHEN running `chita --dashboard`
- THEN the CLI starts the local dashboard for that repository

#### Scenario: Launch dashboard for an explicit repository

- GIVEN an initialized repository at PATH
- WHEN running `chita --dashboard --repo PATH`
- THEN the CLI starts the dashboard for PATH

#### Scenario: Missing repository

- GIVEN no repository can be discovered and no valid `--repo` is supplied
- WHEN running `chita --dashboard`
- THEN the CLI reports an actionable error and exits unsuccessfully
