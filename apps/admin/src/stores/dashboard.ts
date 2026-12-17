import { ref } from 'vue'
import {
  fetchJson,
  type DashboardOverview,
  type DashboardSession,
  type DashboardSnapshot,
  type NetworkSnapshot,
  type PullRequestSummary,
  type IssueSummary,
} from '@/lib/api'

const STREAM_HEARTBEAT_TIMEOUT_MS = 10_000
const overview = ref<DashboardOverview | null>(null)
const network = ref<NetworkSnapshot | null>(null)
const identityName = ref<string | null>(null)
const pullRequests = ref<PullRequestSummary[]>([])
const issues = ref<IssueSummary[]>([])
const loading = ref(true)
const error = ref<string | null>(null)
const streamConnected = ref(false)
const streamError = ref<string | null>(null)
const lastUpdated = ref<string | null>(null)
const searchQuery = ref('')
let eventSource: EventSource | null = null
let refreshInFlight: Promise<void> | null = null
let streamHeartbeat: ReturnType<typeof setTimeout> | null = null

async function refresh() {
  if (refreshInFlight) return refreshInFlight

  loading.value = true
  error.value = null
  const request = (async () => {
    try {
      const [nextOverview, nextNetwork, session, nextPullRequests, nextIssues] = await Promise.all([
        fetchJson<DashboardOverview>('/api/overview'),
        fetchJson<NetworkSnapshot>('/api/nodes'),
        fetchJson<DashboardSession>('/api/session'),
        fetchJson<PullRequestSummary[]>('/api/pull-requests'),
        fetchJson<IssueSummary[]>('/api/issues'),
      ])
      overview.value = nextOverview
      network.value = nextNetwork
      identityName.value = session.identity_name
      pullRequests.value = nextPullRequests
      issues.value = nextIssues
      lastUpdated.value = new Date().toISOString()
    } catch (cause) {
      const detail = cause instanceof Error ? cause.message : 'Error inesperado'
      error.value = `No se pudo actualizar el dashboard: ${detail}`
    } finally {
      loading.value = false
    }
  })()

  refreshInFlight = request
  try {
    await request
  } finally {
    if (refreshInFlight === request) refreshInFlight = null
  }
}

function connect() {
  if (eventSource) return

  void refresh()
  eventSource = new EventSource('/api/events')
  eventSource.addEventListener('open', () => {
    markStreamActive()
  })
  eventSource.addEventListener('snapshot', (event) => {
    try {
      const snapshot = JSON.parse((event as MessageEvent<string>).data) as DashboardSnapshot
      overview.value = snapshot.overview
      network.value = snapshot.network
      lastUpdated.value = snapshot.timestamp
      markStreamActive()
      loading.value = false
    } catch (cause) {
      streamError.value = cause instanceof Error ? cause.message : 'No se pudo leer la actualización en vivo'
    }
  })
  eventSource.addEventListener('dashboard-error', (event) => {
    streamError.value = (event as MessageEvent<string>).data
  })
  eventSource.addEventListener('error', () => {
    streamConnected.value = false
    streamError.value = 'Se perdió la conexión en vivo. El navegador intentará reconectarse automáticamente.'
    clearStreamHeartbeat()
  })
}

function markStreamActive() {
  streamConnected.value = true
  streamError.value = null
  clearStreamHeartbeat()
  streamHeartbeat = setTimeout(() => {
    streamConnected.value = false
    streamError.value = 'No se recibieron actualizaciones en 10 segundos. Comprueba el proceso de Chita e intenta reconectar.'
  }, STREAM_HEARTBEAT_TIMEOUT_MS)
}

function clearStreamHeartbeat() {
  if (streamHeartbeat) {
    clearTimeout(streamHeartbeat)
    streamHeartbeat = null
  }
}

function reconnect() {
  eventSource?.close()
  eventSource = null
  streamConnected.value = false
  streamError.value = null
  clearStreamHeartbeat()
  connect()
}

function disconnect() {
  eventSource?.close()
  eventSource = null
  streamConnected.value = false
  clearStreamHeartbeat()
}

export function useDashboardStore() {
  return {
    overview,
    network,
    identityName,
    pullRequests,
    issues,
    loading,
    error,
    streamConnected,
    streamError,
    lastUpdated,
    searchQuery,
    refresh,
    reconnect,
    connect,
    disconnect,
  }
}
