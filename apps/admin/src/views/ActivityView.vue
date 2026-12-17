<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { RouterLink } from 'vue-router'
import { Activity, ArrowUpRight, GitCommitHorizontal, GitMerge, GitPullRequest, CircleDot, Workflow, UserPlus, Bell } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Card from '@/components/ui/Card.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import { fetchJson } from '@/lib/api'
import { useDashboardStore } from '@/stores/dashboard'

type ActivityEvent = {
  id: string
  ts: string
  repo: string
  actor?: string | null
  kind: string
  summary: string
  meta?: Record<string, unknown>
}

const { overview, network, streamConnected, lastUpdated, searchQuery } = useDashboardStore()
const events = ref<ActivityEvent[]>([])
const loading = ref(true)
const kindFilter = ref('all')

async function loadEvents() {
  loading.value = true
  try {
    events.value = await fetchJson<ActivityEvent[]>('/api/activity?limit=200')
  } catch {
    events.value = []
  } finally {
    loading.value = false
  }
}

onMounted(loadEvents)

const commitEvents = computed<ActivityEvent[]>(() => (overview.value?.commits ?? []).map((c) => ({
  id: `commit-${c.id}`,
  ts: c.timestamp,
  repo: overview.value?.repository ?? 'repo',
  actor: c.author,
  kind: 'commit.created',
  summary: c.message,
  meta: { short_id: c.short_id, commit_id: c.id },
})))

const mergedFeed = computed(() => {
  const byId = new Map<string, ActivityEvent>()
  for (const e of events.value) byId.set(e.id, e)
  for (const c of commitEvents.value) if (!byId.has(c.id)) byId.set(c.id, c)
  return Array.from(byId.values()).sort((a, b) => String(b.ts).localeCompare(String(a.ts)))
})

const kinds = computed(() => {
  const set = new Set<string>()
  for (const e of mergedFeed.value) set.add(e.kind)
  return ['all', ...Array.from(set).sort()]
})

const filtered = computed(() => {
  const q = searchQuery.value.trim().toLocaleLowerCase()
  return mergedFeed.value.filter((e) => {
    if (kindFilter.value !== 'all' && e.kind !== kindFilter.value) return false
    if (!q) return true
    return [e.summary, e.actor ?? '', e.kind, e.repo].some(v => v.toLocaleLowerCase().includes(q))
  })
})

function formatDate(value: string) {
  const d = new Date(value)
  return Number.isNaN(d.getTime()) ? value : d.toLocaleString('es-ES', { dateStyle: 'medium', timeStyle: 'short' })
}

function iconFor(kind: string) {
  if (kind.startsWith('commit')) return GitCommitHorizontal
  if (kind.startsWith('pr.merged')) return GitMerge
  if (kind.startsWith('pr.')) return GitPullRequest
  if (kind.startsWith('issue.')) return CircleDot
  if (kind.startsWith('action.')) return Workflow
  if (kind.startsWith('peer.')) return UserPlus
  return Bell
}

function labelFor(kind: string) {
  const map: Record<string, string> = {
    'commit.created': 'Commit',
    'pr.created': 'PR creada',
    'pr.merged': 'PR mezclado',
    'pr.approved': 'PR aprobada',
    'pr.comment': 'Comentario PR',
    'issue.created': 'Issue creada',
    'issue.closed': 'Issue cerrada',
    'issue.reopened': 'Issue reabierta',
    'issue.comment': 'Comentario issue',
    'action.run.started': 'Action iniciada',
    'action.run.finished': 'Action finalizada',
    'peer.added': 'Peer agregado',
    'peer.approved': 'Peer aprobado',
  }
  return map[kind] ?? kind
}

function variantFor(kind: string): 'success' | 'merged' | 'warning' | 'muted' | 'default' {
  if (kind.includes('merged') || kind.includes('finished') || kind.includes('closed')) return 'merged'
  if (kind.includes('created') || kind.includes('approved') || kind.includes('added')) return 'success'
  if (kind.includes('started')) return 'warning'
  return 'muted'
}
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Centro de actividad</p>
        <h1 class="text-2xl font-semibold tracking-tight">Actividad</h1>
        <p class="mt-1 text-sm text-muted-foreground">Feed unificado del repo: commits, PRs, issues, actions y peers (base para monitoreo de organización).</p>
      </div>
      <div class="flex items-center gap-2">
        <Badge :variant="streamConnected ? 'success' : 'warning'">
          <Activity class="size-3" /> {{ streamConnected ? 'En vivo' : 'Reconectando' }}
        </Badge>
        <button class="rounded-md border border-border bg-muted px-3 py-2 text-xs hover:bg-accent" @click="loadEvents">Actualizar</button>
      </div>
    </div>

    <div class="grid gap-3 sm:grid-cols-4">
      <Card class="p-4"><p class="text-xs text-muted-foreground">Eventos</p><p class="mt-2 text-2xl font-semibold">{{ filtered.length }}</p></Card>
      <Card class="p-4"><p class="text-xs text-muted-foreground">Commits</p><p class="mt-2 text-2xl font-semibold">{{ mergedFeed.filter(e=>e.kind==='commit.created').length }}</p></Card>
      <Card class="p-4"><p class="text-xs text-muted-foreground">PRs / Issues</p><p class="mt-2 text-2xl font-semibold">{{ mergedFeed.filter(e=>e.kind.startsWith('pr.')||e.kind.startsWith('issue.')).length }}</p></Card>
      <Card class="p-4"><p class="text-xs text-muted-foreground">Actions</p><p class="mt-2 text-2xl font-semibold">{{ mergedFeed.filter(e=>e.kind.startsWith('action.')).length }}</p></Card>
    </div>

    <Card class="overflow-hidden">
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border px-5 py-4">
        <div>
          <h2 class="text-sm font-semibold">Feed de actividad</h2>
          <p class="mt-1 text-xs text-muted-foreground">Eventos del repositorio (append-only). Filtra por tipo o busca por texto.</p>
        </div>
        <div class="flex items-center gap-2">
          <select v-model="kindFilter" class="rounded-md border border-border bg-[#0f1413] px-2.5 py-2 text-xs text-foreground">
            <option v-for="k in kinds" :key="k" :value="k">{{ k === 'all' ? 'Todos los tipos' : k }}</option>
          </select>
        </div>
      </div>

      <div v-if="loading && !mergedFeed.length" class="space-y-3 px-5 py-5">
        <div v-for="n in 6" :key="n" class="flex items-center justify-between gap-3">
          <div class="space-y-2 flex-1"><Skeleton class="h-4 w-2/3" /><Skeleton class="h-3 w-1/3" /></div>
          <Skeleton class="h-3 w-24" />
        </div>
      </div>
      <div v-else-if="!filtered.length" class="py-12 text-center text-sm text-muted-foreground">
        {{ searchQuery || kindFilter !== 'all' ? 'No hay coincidencias para el filtro.' : 'Aún no hay eventos. Las acciones nuevas (runs, PRs/issues, peers) aparecerán aquí.' }}
      </div>
      <div v-else class="divide-y divide-border">
        <div v-for="e in filtered" :key="e.id" class="flex flex-wrap items-start justify-between gap-3 px-5 py-3.5">
          <div class="flex min-w-0 items-start gap-3">
            <div class="mt-0.5 grid size-8 shrink-0 place-items-center rounded-full border border-border bg-muted text-primary">
              <component :is="iconFor(e.kind)" class="size-4" />
            </div>
            <div class="min-w-0">
              <div class="flex flex-wrap items-center gap-2">
                <Badge :variant="variantFor(e.kind)">{{ labelFor(e.kind) }}</Badge>
                <p class="truncate text-sm font-medium text-foreground">{{ e.summary }}</p>
              </div>
              <p class="mt-1 flex flex-wrap items-center gap-1.5 text-xs text-muted-foreground">
                <span class="font-medium text-foreground/80">{{ e.actor || 'sistema' }}</span>
                <span>·</span>
                <span>{{ e.repo }}</span>
                <template v-if="e.meta && (e.meta as any).short_id">
                  <span>·</span>
                  <span class="font-mono">{{ (e.meta as any).short_id }}</span>
                </template>
              </p>
            </div>
          </div>
          <div class="flex items-center gap-2">
            <time class="text-xs text-muted-foreground">{{ formatDate(e.ts) }}</time>
            <RouterLink v-if="e.meta && (e.meta as any).commit_id" :to="`/commits/${(e.meta as any).commit_id}`" class="text-muted-foreground hover:text-foreground"><ArrowUpRight class="size-3.5" /></RouterLink>
          </div>
        </div>
      </div>
      <p v-if="lastUpdated" class="border-t border-border px-5 py-3 text-[11px] text-muted-foreground">
        Última actualización: {{ formatDate(lastUpdated) }}.
      </p>
    </Card>

    <Card class="p-5">
      <h2 class="text-sm font-semibold">Estado de red (org / nodo)</h2>
      <p class="mt-2 text-sm text-muted-foreground">{{ network?.message ?? 'Comprobando configuración de red.' }}</p>
      <p class="mt-2 text-xs text-muted-foreground">Peers conectados: {{ network?.peers.filter((peer) => peer.connected).length ?? 0 }}. El rol de nodo (member/coordinator) se configura en config de red; el coordinador puede actuar como agregador.</p>
    </Card>
  </div>
</template>
