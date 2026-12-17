<script setup lang="ts">
import { computed, ref, onMounted, watch } from 'vue'
import { RouterLink } from 'vue-router'
import {
  Activity,
  ArrowUpRight,
  CircleAlert,
  Copy,
  FileCode2,
  GitBranch,
  GitCommitHorizontal,
  Radio,
  RefreshCw,
} from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import { fetchJson } from '@/lib/api'
import { useDashboardStore } from '@/stores/dashboard'

const { overview, network, loading, searchQuery, refresh: refreshStore, lastUpdated } = useDashboardStore()

async function refresh() {
  await refreshStore()
  void loadContributions()
}
const showClone = ref(false)
const cloneUrl = ref<string | null>(null)
const cloneError = ref<string | null>(null)
const copiedClone = ref(false)

async function openClone() {
  showClone.value = true
  cloneError.value = null
  try {
    const t = await fetchJson<{ invite_url: string | null }>('/api/trust')
    cloneUrl.value = t.invite_url
  } catch (e) { cloneError.value = e instanceof Error ? e.message : String(e) }
}
async function copyClone() {
  if (!cloneUrl.value) return
  try { await navigator.clipboard.writeText(cloneUrl.value) } catch { /* noop */ }
  copiedClone.value = true
  window.setTimeout(() => (copiedClone.value = false), 1500)
}
void copyClone
const changes = computed(() => (overview.value?.staged.length ?? 0)
  + (overview.value?.unstaged.length ?? 0)
  + (overview.value?.untracked.length ?? 0))
const connectedPeers = computed(() => network.value?.peers.filter((peer) => peer.connected).length ?? 0)
const contributions = ref<Array<{ date: string; count: number }>>([])
const contributionsTotal = ref(0)
const contributionsMax = ref(0)
const contributionsLoading = ref(false)

async function loadContributions() {
  contributionsLoading.value = true
  try {
    const data = await fetchJson<{ days: Array<{ date: string; count: number }>; total: number; max: number }>('/api/contributions?days=365')
    contributions.value = data.days || []
    contributionsTotal.value = data.total || 0
    contributionsMax.value = data.max || 0
  } catch {
    contributions.value = []
    contributionsTotal.value = 0
    contributionsMax.value = 0
  } finally {
    contributionsLoading.value = false
  }
}

onMounted(() => { void loadContributions() })
watch(() => overview.value?.current_branch, () => { void loadContributions() })

const latestCommits = computed(() => {
  const query = searchQuery.value.trim().toLocaleLowerCase()
  return (overview.value?.commits ?? [])
    .filter((commit) => !query
      || commit.message.toLocaleLowerCase().includes(query)
      || commit.author.toLocaleLowerCase().includes(query)
      || commit.short_id.toLocaleLowerCase().includes(query))
    .slice(0, 6)
})

const changeGroups = computed(() => [
  { label: 'En staging', count: overview.value?.staged.length ?? 0 },
  { label: 'Modificados', count: overview.value?.unstaged.length ?? 0 },
  { label: 'Sin seguimiento', count: overview.value?.untracked.length ?? 0 },
])


const contributionWeeks = computed(() => {
  const days = contributions.value
  if (!days.length) return [] as Array<Array<{ date: string; count: number; level: number; inYear: boolean }>>
  // pad start to Sunday
  const first = new Date(days[0].date + 'T00:00:00')
  const pad = first.getDay() // 0=Sun
  const cells: Array<{ date: string; count: number; level: number; inYear: boolean }> = []
  for (let i=0;i<pad;i++) cells.push({ date: '', count: 0, level: 0, inYear: false })
  const max = Math.max(1, contributionsMax.value)
  for (const d of days) {
    const c = d.count || 0
    let level = 0
    if (c > 0) {
      const r = c / max
      level = r <= 0.25 ? 1 : r <= 0.5 ? 2 : r <= 0.75 ? 3 : 4
    }
    cells.push({ date: d.date, count: c, level, inYear: true })
  }
  while (cells.length % 7 !== 0) cells.push({ date: '', count: 0, level: 0, inYear: false })
  const weeks: Array<Array<{ date: string; count: number; level: number; inYear: boolean }>> = []
  for (let i=0;i<cells.length;i+=7) weeks.push(cells.slice(i,i+7))
  return weeks
})

const contributionMonths = computed(() => {
  const weeks = contributionWeeks.value
  const labels: Array<{ label: string; index: number }> = []
  let lastMonth = -1
  weeks.forEach((week, i) => {
    const firstReal = week.find(d => d.inYear)
    if (!firstReal) return
    const m = new Date(firstReal.date + 'T00:00:00').getMonth()
    if (m !== lastMonth) {
      labels.push({ label: new Date(firstReal.date + 'T00:00:00').toLocaleDateString('es-ES', { month: 'short' }).replace('.', ''), index: i })
      lastMonth = m
    }
  })
  return labels
})

function contributionColor(level: number) {
  if (level <= 0) return '#1a2421'
  if (level === 1) return '#3a4a12'
  if (level === 2) return '#6a8a18'
  if (level === 3) return '#a3d400'
  return '#c6ff00'
}

function contributionTitle(day: { date: string; count: number; inYear: boolean }) {
  if (!day.inYear) return ''
  const d = new Date(day.date + 'T00:00:00')
  const label = d.toLocaleDateString('es-ES', { day: '2-digit', month: 'short', year: 'numeric' })
  return `${label}: ${day.count} ${day.count === 1 ? 'contribución' : 'contribuciones'}`
}

type GraphNode = {
  id: string
  short: string
  message: string
  author: string
  timestamp: string
  parents: string[]
  lane: number
  x: number
  y: number
  color: string
  merge: boolean
}
type GraphEdge = { from: string; to: string; color: string; merge: boolean }

const graphColors = ['#c6ff00','#7dd3fc','#f59e8b','#c4b5fd','#fbbf24','#34d399','#f472b6']

function graphPath(edge: GraphEdge, nodes: GraphNode[]) {
  const from = nodes.find(n => n.id === edge.from)
  const to = nodes.find(n => n.id === edge.to)
  if (!from || !to) return ''
  if (from.lane === to.lane) return `M ${from.x} ${from.y} L ${to.x} ${to.y}`
  const midY = from.y + (to.y - from.y) * 0.45
  return `M ${from.x} ${from.y} L ${from.x} ${midY} L ${to.x} ${midY} L ${to.x} ${to.y}`
}

const commitGraph = computed(() => {
  const commits = (overview.value?.commits ?? []).slice(0, 18)
  const nodes: GraphNode[] = []
  const edges: GraphEdge[] = []
  const laneOf = new Map<string, number>()
  const lanes: Array<string | null> = []
  const rowH = 34
  const colW = 16
  const left = 14
  const top = 16

  function allocLane(commitId: string): number {
    const existing = laneOf.get(commitId)
    if (existing !== undefined) return existing
    let lane = lanes.findIndex(v => v === null)
    if (lane === -1) { lane = lanes.length; lanes.push(commitId) }
    else lanes[lane] = commitId
    laneOf.set(commitId, lane)
    return lane
  }

  commits.forEach((c, i) => {
    const id = c.id
    let lane = laneOf.get(id)
    if (lane === undefined) {
      lane = allocLane(id)
    } else {
      lanes[lane] = id
    }
    lanes[lane] = id
    laneOf.set(id, lane)

    const parents = (c.parent_ids || []).filter(Boolean)
    const node: GraphNode = {
      id,
      short: c.short_id,
      message: c.message,
      author: c.author,
      timestamp: c.timestamp,
      parents,
      lane,
      x: left + lane * colW,
      y: top + i * rowH,
      color: graphColors[lane % graphColors.length],
      merge: parents.length > 1,
    }
    nodes.push(node)

    if (parents.length === 0) {
      lanes[lane] = null
    } else {
      const first = parents[0]
      const firstExisting = laneOf.get(first)
      if (firstExisting !== undefined && firstExisting !== lane) {
        edges.push({ from: id, to: first, color: node.color, merge: true })
        lanes[lane] = null
      } else {
        laneOf.set(first, lane)
        lanes[lane] = first
        edges.push({ from: id, to: first, color: node.color, merge: false })
      }
      for (let p = 1; p < parents.length; p++) {
        const pid = parents[p]
        const pl = allocLane(pid)
        edges.push({ from: id, to: pid, color: graphColors[pl % graphColors.length], merge: true })
      }
    }
  })

  const maxLane = nodes.reduce((m,n) => Math.max(m, n.lane), 0)
  const width = left + maxLane * colW + 24
  const height = top + Math.max(0, nodes.length - 1) * rowH + 20
  const edgePaths = edges.map(e => ({ ...e, d: graphPath(e, nodes) })).filter(e => e.d)
  return { nodes, edges: edgePaths, width, height, rowH, colW, left, top }
})

function formatDate(value: string) {
  return new Date(value).toLocaleString('es-ES', { dateStyle: 'medium', timeStyle: 'short' })
}
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Workspace local</p>
        <h1 class="text-2xl font-semibold tracking-tight">Resumen</h1>
        <p class="mt-1 text-sm text-muted-foreground">Estado del repositorio y actividad reciente.</p>
      </div>
      <div class="flex items-center gap-3">
        <p v-if="lastUpdated" class="hidden text-[11px] text-muted-foreground md:block">
          Actualizado {{ formatDate(lastUpdated) }}
        </p>
        <Button variant="outline" size="sm" @click="openClone">
          <Copy class="size-3.5" />
          Clonar
        </Button>
        <Button variant="outline" size="sm" :disabled="loading" @click="refresh">
          <RefreshCw class="size-3.5" :class="loading ? 'animate-spin' : ''" />
          Actualizar
        </Button>
      </div>
    </div>

    <template v-if="!overview">
      <div class="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
        <Card v-for="n in 4" :key="n" class="p-4 space-y-3">
          <Skeleton class="h-3 w-24" />
          <Skeleton class="h-7 w-20" />
          <Skeleton class="h-3 w-32" />
        </Card>
      </div>
      <div class="grid gap-4 xl:grid-cols-[minmax(0,1.8fr)_minmax(300px,0.9fr)]">
        <Card class="p-5 space-y-4"><Skeleton class="h-4 w-40" /><Skeleton class="h-[190px] w-full" /></Card>
        <Card class="p-5 space-y-4"><Skeleton class="h-4 w-40" /><Skeleton class="h-4 w-full" /><Skeleton class="h-4 w-full" /><Skeleton class="h-4 w-2/3" /></Card>
      </div>
      <div class="grid gap-4 xl:grid-cols-[minmax(0,1.8fr)_minmax(300px,0.9fr)]">
        <Card class="p-5 space-y-3"><Skeleton class="h-4 w-36" /><Skeleton class="h-12 w-full" /><Skeleton class="h-12 w-full" /><Skeleton class="h-12 w-full" /></Card>
        <Card class="p-5 space-y-3"><Skeleton class="h-4 w-28" /><Skeleton class="h-10 w-full" /><Skeleton class="h-10 w-full" /></Card>
      </div>
    </template>

    <template v-else>
    <div class="grid gap-3 sm:grid-cols-2 xl:grid-cols-4">
      <Card class="p-4">
        <div class="flex items-start justify-between gap-3">
          <div class="min-w-0">
            <p class="text-xs text-muted-foreground">Repositorio</p>
            <p class="mt-3 truncate text-lg font-semibold">{{ overview?.repository ?? '—' }}</p>
          </div>
          <div class="rounded-md border border-primary/20 bg-primary/10 p-2 text-primary"><FileCode2 class="size-4" /></div>
        </div>
        <p class="mt-3 text-[11px] text-muted-foreground">Admin local · solo este repositorio</p>
      </Card>
      <Card class="p-4">
        <div class="flex items-start justify-between gap-3">
          <div>
            <p class="text-xs text-muted-foreground">Commits recientes</p>
            <p class="mt-3 text-2xl font-semibold tabular-nums">{{ overview?.commits.length ?? '—' }}</p>
          </div>
          <div class="rounded-md border border-primary/20 bg-primary/10 p-2 text-primary"><GitCommitHorizontal class="size-4" /></div>
        </div>
        <p class="mt-3 text-[11px] text-muted-foreground">Máximo 20 registros recientes</p>
      </Card>
      <Card class="p-4">
        <div class="flex items-start justify-between gap-3">
          <div>
            <p class="text-xs text-muted-foreground">Ramas</p>
            <p class="mt-3 text-2xl font-semibold tabular-nums">{{ overview?.branches.length ?? '—' }}</p>
          </div>
          <div class="rounded-md border border-primary/20 bg-primary/10 p-2 text-primary"><GitBranch class="size-4" /></div>
        </div>
        <p class="mt-3 truncate text-[11px] text-muted-foreground">
          Actual: {{ overview?.current_branch ?? 'Sin rama activa' }}
        </p>
      </Card>
      <Card class="p-4">
        <div class="flex items-start justify-between gap-3">
          <div>
            <p class="text-xs text-muted-foreground">Cambios locales</p>
            <p class="mt-3 text-2xl font-semibold tabular-nums">{{ changes }}</p>
          </div>
          <div class="rounded-md border border-amber-400/20 bg-amber-400/10 p-2 text-amber-200">
            <CircleAlert class="size-4" />
          </div>
        </div>
        <p class="mt-3 text-[11px] text-muted-foreground">
          {{ overview?.staged.length ?? 0 }} en staging · {{ overview?.untracked.length ?? 0 }} sin seguimiento
        </p>
      </Card>
    </div>

    <div class="grid gap-4 xl:grid-cols-[minmax(0,1.8fr)_minmax(300px,0.9fr)]">
      <Card class="overflow-hidden">
        <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border px-5 py-4">
          <div>
            <h2 class="text-sm font-semibold">Contribuciones</h2>
            <p class="mt-1 text-xs text-muted-foreground">Último año · {{ contributionsTotal }} contribución(es) en este repositorio</p>
          </div>
          <Badge variant="outline"><GitCommitHorizontal class="size-3" /> {{ contributionsTotal }} total</Badge>
        </div>
        <div class="px-4 pb-4 pt-4 sm:px-5">
          <div v-if="contributionsLoading" class="grid h-[190px] place-items-center text-sm text-muted-foreground">Cargando contribuciones…</div>
          <div v-else-if="!contributions.length" class="grid h-[190px] place-items-center text-center">
            <div>
              <Activity class="mx-auto size-7 text-muted-foreground" />
              <p class="mt-3 text-sm font-medium">Aún no hay actividad</p>
              <p class="mt-1 text-xs text-muted-foreground">Los commits aparecerán en este gráfico.</p>
            </div>
          </div>
          <div v-else class="w-full">
            <div class="mb-3 grid text-[11px] text-muted-foreground" :style="{ gridTemplateColumns: '34px repeat(' + contributionWeeks.length + ', minmax(0,1fr))', columnGap: '4px' }">
              <span></span>
              <template v-for="(_week, wi) in contributionWeeks" :key="'m-'+wi">
                <span class="whitespace-nowrap overflow-visible">{{ contributionMonths.find(m => m.index === wi)?.label || '' }}</span>
              </template>
            </div>
            <div class="grid" :style="{ gridTemplateColumns: '34px repeat(' + contributionWeeks.length + ', minmax(0,1fr))', columnGap: '4px' }">
              <div class="grid grid-rows-7" style="row-gap:6px">
                <span class="text-[11px] leading-none text-muted-foreground self-center"></span>
                <span class="text-[11px] leading-none text-muted-foreground self-center">Lun</span>
                <span class="text-[11px] leading-none text-muted-foreground self-center"></span>
                <span class="text-[11px] leading-none text-muted-foreground self-center">Mié</span>
                <span class="text-[11px] leading-none text-muted-foreground self-center"></span>
                <span class="text-[11px] leading-none text-muted-foreground self-center">Vie</span>
                <span class="text-[11px] leading-none text-muted-foreground self-center"></span>
              </div>
              <div v-for="(week, wi) in contributionWeeks" :key="wi" class="grid grid-rows-7" style="row-gap:6px">
                <div
                  v-for="(day, di) in week"
                  :key="di"
                  class="aspect-square w-full rounded-[3px]"
                  :style="{ backgroundColor: day.inYear ? contributionColor(day.level) : 'transparent' }"
                  :title="contributionTitle(day)"
                />
              </div>
            </div>
            <div class="mt-3 flex items-center justify-end gap-2 text-[10px] text-muted-foreground">
              <span>Menos</span>
              <span class="size-[11px] rounded-[2px]" style="background:#1a2421"></span>
              <span class="size-[11px] rounded-[2px]" style="background:#3a4a12"></span>
              <span class="size-[11px] rounded-[2px]" style="background:#6a8a18"></span>
              <span class="size-[11px] rounded-[2px]" style="background:#a3d400"></span>
              <span class="size-[11px] rounded-[2px]" style="background:#c6ff00"></span>
              <span>Más</span>
            </div>
          </div>
        </div>
      </Card>

      <Card class="overflow-hidden">
        <div class="border-b border-border px-5 py-4">
          <h2 class="text-sm font-semibold">Estado del árbol de trabajo</h2>
          <p class="mt-1 text-xs text-muted-foreground">Archivos locales que requieren atención.</p>
        </div>
        <div class="space-y-5 px-5 py-5">
          <div v-if="changes === 0" class="rounded-md border border-primary/20 bg-primary/[0.06] px-3 py-3">
            <p class="text-xs font-medium text-primary">Árbol de trabajo limpio</p>
            <p class="mt-1 text-[11px] text-muted-foreground">No hay cambios pendientes en este repositorio.</p>
          </div>
          <div v-for="group in changeGroups" :key="group.label">
            <div class="mb-2 flex items-center justify-between text-xs">
              <span class="text-muted-foreground">{{ group.label }}</span>
              <span class="font-mono tabular-nums">{{ group.count }}</span>
            </div>
            <div class="h-1.5 overflow-hidden rounded-full bg-muted">
              <div
                class="h-full rounded-full bg-primary transition-[width]"
                :style="{ width: `${changes ? Math.max(6, group.count / changes * 100) : 0}%` }"
              />
            </div>
          </div>
          <div class="border-t border-border pt-4">
            <div class="flex items-center justify-between">
              <div class="flex items-center gap-2">
                <Radio class="size-4 text-primary" />
                <span class="text-xs font-medium">Nodos conectados</span>
              </div>
              <Badge :variant="network?.state === 'connected' ? 'success' : 'muted'">{{ connectedPeers }}</Badge>
            </div>
            <p class="mt-2 text-[11px] text-muted-foreground">
              {{ network?.state === 'connected' ? network.message : 'La red privada no está conectada.' }}
            </p>
            <RouterLink to="/nodes" class="mt-3 inline-flex items-center gap-1 text-xs text-primary hover:text-emerald-300">
              Ver estado de red <ArrowUpRight class="size-3" />
            </RouterLink>
          </div>
        </div>
      </Card>
    </div>

    <div class="grid gap-4 xl:grid-cols-[minmax(0,1.8fr)_minmax(300px,0.9fr)]">
      <Card class="overflow-hidden">
        <div class="flex items-center justify-between border-b border-border px-5 py-4">
          <div>
            <h2 class="text-sm font-semibold">Commits recientes</h2>
            <p class="mt-1 text-xs text-muted-foreground">Historial disponible en la rama actual.</p>
          </div>
          <RouterLink to="/commits" class="inline-flex items-center gap-1 text-xs text-primary hover:text-emerald-300">
            Ver historial <ArrowUpRight class="size-3" />
          </RouterLink>
        </div>
        <div v-if="!latestCommits.length" class="px-5 py-10 text-center">
          <p class="text-sm font-medium">{{ searchQuery ? 'No hay coincidencias' : 'No hay commits todavía' }}</p>
          <p class="mt-1 text-xs text-muted-foreground">
            {{ searchQuery ? 'Prueba otro término de búsqueda.' : 'El historial aparecerá cuando crees el primer commit.' }}
          </p>
        </div>
        <div v-else class="divide-y divide-border">
          <RouterLink v-for="commit in latestCommits" :key="commit.id" :to="`/commits/${commit.id}`" class="flex items-center gap-3 px-5 py-3.5 transition hover:bg-muted/40">
            <div class="grid size-8 shrink-0 place-items-center rounded-full border border-border bg-muted" :class="commit.message.toLowerCase().includes('merge') ? 'text-violet-300 border-violet-500/30 bg-violet-500/10' : 'text-primary'">
              <GitCommitHorizontal class="size-4" />
            </div>
            <div class="min-w-0 flex-1">
              <p class="truncate text-sm font-medium text-foreground">{{ commit.message }}</p>
              <p class="mt-1 flex flex-wrap items-center gap-1.5 text-[11px] text-muted-foreground">
                <span class="font-medium text-foreground/80">{{ commit.author }}</span>
                <span>·</span>
                <span>{{ formatDate(commit.timestamp) }}</span>
              </p>
            </div>
            <Badge variant="outline" class="shrink-0 font-mono">{{ commit.short_id }}</Badge>
            <ArrowUpRight class="size-3.5 shrink-0 text-muted-foreground" />
          </RouterLink>
        </div>
      </Card>

      <Card class="overflow-hidden">
        <div class="border-b border-border px-5 py-4">
          <h2 class="text-sm font-semibold">Graph</h2>
          <p class="mt-1 text-xs text-muted-foreground">Grafo de commits, merges y bifurcaciones (historial reciente).</p>
        </div>
        <div class="p-4">
          <div v-if="!commitGraph.nodes.length" class="grid h-[180px] place-items-center text-sm text-muted-foreground">Sin commits para graficar.</div>
          <div v-else class="overflow-auto">
            <div class="min-w-[520px]" :style="{ height: commitGraph.height + 'px' }">
              <div class="relative" :style="{ width: '100%', height: commitGraph.height + 'px' }">
                <svg :width="commitGraph.width" :height="commitGraph.height" class="absolute left-0 top-0">
                  <path
                    v-for="(edge, i) in commitGraph.edges"
                    :key="i"
                    :d="(edge as any).d"
                    fill="none"
                    :stroke="edge.color"
                    stroke-width="2"
                    stroke-linecap="round"
                    stroke-linejoin="round"
                    opacity="0.9"
                  />
                  <g v-for="node in commitGraph.nodes" :key="node.id">
                    <circle :cx="node.x" :cy="node.y" r="5" :fill="node.color" />
                    <circle v-if="node.merge" :cx="node.x" :cy="node.y" r="2" fill="#111615" />
                  </g>
                </svg>

                <div class="absolute inset-0" :style="{ paddingLeft: (commitGraph.width + 8) + 'px' }">
                  <RouterLink
                    v-for="node in commitGraph.nodes"
                    :key="node.id + '-row'"
                    :to="`/commits/${node.id}`"
                    class="absolute left-0 right-0 flex items-center gap-3 pr-2 hover:bg-muted/30 rounded"
                    :style="{ top: (node.y - 14) + 'px', height: '28px', paddingLeft: (commitGraph.width + 8) + 'px' }"
                  >
                    <span class="shrink-0 font-mono text-[10px] text-muted-foreground">{{ node.short }}</span>
                    <span class="min-w-0 flex-1 truncate text-xs text-foreground/90">{{ node.message }}</span>
                    <span class="hidden shrink-0 text-[10px] text-muted-foreground xl:inline">{{ node.author }}</span>
                  </RouterLink>
                </div>
              </div>
            </div>
          </div>
        </div>
      </Card>
    </div>

    <p v-if="searchQuery" class="sr-only" aria-live="polite">
      Búsqueda aplicada a los commits y ramas de este repositorio.
    </p>
    </template>
  </div>

  <div v-if="showClone" class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" @click.self="showClone=false">
    <div class="w-full max-w-2xl rounded-xl border border-border bg-[#111615] p-5 shadow-2xl">
      <div class="flex items-start justify-between gap-3">
        <div>
          <h3 class="text-base font-semibold text-foreground">Clonar repositorio</h3>
          <p class="mt-1 text-sm text-muted-foreground">Copia la URI del repo para clonarlo.</p>
        </div>
        <button class="rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs hover:bg-accent" @click="showClone=false">Cerrar</button>
      </div>
      <div class="mt-4 space-y-3">
        <p class="text-xs font-medium text-muted-foreground">URI (chita://)</p>
        <code class="block overflow-x-auto rounded-md border border-border bg-[#0f1413] px-3 py-3 text-xs text-foreground/90">{{ cloneUrl ?? 'No disponible. Configura listen_addr (chita network setup) y recarga.' }}</code>
        <p v-if="cloneError" class="text-xs text-red-300">{{ cloneError }}</p>
        <div class="flex justify-end gap-2">
          <button class="inline-flex items-center gap-2 rounded-md border border-border bg-muted px-3 py-2 text-sm hover:bg-accent disabled:opacity-50" :disabled="!cloneUrl" @click="copyClone"><Copy class="size-4" /> {{ copiedClone ? 'Copiado' : 'Copiar URI' }}</button>
        </div>
      </div>
    </div>
  </div>
</template>
