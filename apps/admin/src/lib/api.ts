export interface ChangedPath {
  path: string
  status: string
}

export interface CommitSummary {
  id: string
  short_id: string
  message: string
  author: string
  timestamp: string
  parent_ids?: string[]
}

export interface CommitFileChange {
  path: string
  status: 'added' | 'deleted' | 'modified' | 'mode_changed'
  additions: number
  deletions: number
  binary: boolean
  truncated: boolean
  diff: string | null
}

export interface CommitDetails {
  commit: CommitSummary
  parent_id: string | null
  files: CommitFileChange[]
  insertions: number
  deletions: number
  truncated: boolean
}

export interface BranchSummary {
  name: string
  target_commit: string
  is_current: boolean
}

export interface DashboardOverview {
  repository: string
  repository_path: string
  repository_url: string
  current_branch: string | null
  branches: BranchSummary[]
  staged: ChangedPath[]
  unstaged: ChangedPath[]
  untracked: string[]
  commits: CommitSummary[]
}

export interface PeerSummary {
  peer_id: string
  connected: boolean
  latency_ms: number | null
  last_error: string | null
  alias?: string | null
}

export interface NetworkSnapshot {
  state: 'checking' | 'not_configured' | 'connecting' | 'connected' | 'error'
  message: string
  local_peer_id: string | null
  peers: PeerSummary[]
}

export interface DashboardSnapshot {
  overview: DashboardOverview
  network: NetworkSnapshot
  timestamp: string
}

export interface TreeEntrySummary {
  name: string
  path: string
  kind: 'directory' | 'file'
  object_id: string
}

export interface TreeListing {
  revision: string
  path: string
  entries: TreeEntrySummary[]
}

export interface BlobPreview {
  path: string
  content: string
}

export interface DashboardSession {
  identity_name: string
}

export interface PullRequestComment {
  id: string
  author: string
  body: string
  created_at: string
  updated_at?: string | null
}

export interface PullRequestApproval {
  author: string
  created_at: string
}

export interface PullRequestSummary {
  id: string
  title: string
  description: string
  source_branch: string
  target_branch: string
  status: 'open' | 'merged' | 'closed'
  author: string
  assignee: string | null
  created_at: string
  updated_at: string
  comments: PullRequestComment[]
  approvals: PullRequestApproval[]
  merged_commit: string | null
  merged_by: string | null
}

export interface PullRequestComparison {
  source_exists: boolean
  target_exists: boolean
  source_commit: string | null
  target_commit: string | null
  ahead_by: number
  behind_by: number
  merge_kind: 'fast_forward' | 'merge_commit' | 'up_to_date' | 'diverged' | 'target_ahead' | 'missing_source' | 'missing_target' | 'missing_both'
  can_merge: boolean
  merge_block_reason: string | null
  commits: CommitSummary[]
  files: CommitFileChange[]
  insertions: number
  deletions: number
  truncated: boolean
  conflicts: string[]
}

export interface PullRequestDetail {
  pull_request: PullRequestSummary
  comparison: PullRequestComparison
}

export interface IssueComment {
  id: string
  author: string
  body: string
  created_at: string
}

export interface IssueSummary {
  id: string
  title: string
  body: string
  status: 'open' | 'closed'
  author: string
  assignee: string | null
  labels: string[]
  created_at: string
  updated_at: string
  comments: IssueComment[]
}
const REQUEST_TIMEOUT_MS = 8_000

async function requestJson<T>(path: string, init: RequestInit = {}): Promise<T> {
  const controller = new AbortController()
  const timeout = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS)

  try {
    const response = await fetch(path, { ...init, signal: controller.signal })
    if (!response.ok) {
      if (response.status === 401) {
        throw new Error('Sesión no autenticada. Abre la URL de sesión que imprimió `chita --dashboard`.')
      }
      const text = await response.text()
      throw new Error(text || `El servidor respondió con HTTP ${response.status}`)
    }
    return response.json() as Promise<T>
  } catch (cause) {
    if (controller.signal.aborted) {
      throw new Error(`La solicitud superó el límite de ${REQUEST_TIMEOUT_MS / 1000} segundos`)
    }
    throw cause
  } finally {
    clearTimeout(timeout)
  }
}

export async function fetchJson<T>(path: string): Promise<T> {
  return requestJson<T>(path)
}

export async function postJson<T>(path: string, body: unknown): Promise<T> {
  return requestJson<T>(path, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
}