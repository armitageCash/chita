<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { RouterLink, useRoute } from 'vue-router'
import { GitPullRequest, Plus } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Card from '@/components/ui/Card.vue'
import Select from '@/components/ui/Select.vue'
import MarkdownEditor from '@/components/ui/MarkdownEditor.vue'
import Avatar from '@/components/ui/Avatar.vue'
import { fetchJson, postJson, type PullRequestSummary } from '@/lib/api'
import { useDashboardStore } from '@/stores/dashboard'

const { pullRequests, searchQuery, overview, refresh, identityName } = useDashboardStore()
const route = useRoute()

const openForm = ref(false)
const busy = ref(false)
const formError = ref<string | null>(null)
const title = ref('')
const sourceBranch = ref('')
const targetBranch = ref('main')
const description = ref('')
const assignee = ref('')
const statusFilter = ref<'all' | 'open' | 'merged' | 'closed'>('all')

type CompareResult = {
  ahead_by: number
  behind_by: number
  merge_kind: string
  can_merge: boolean
  merge_block_reason: string | null
  commits: Array<{ id: string; short_id: string; message: string; author: string; timestamp: string }>
  files: Array<{ path: string; status: string; additions: number; deletions: number; binary: boolean }>
  insertions: number
  deletions: number
  truncated: boolean
  conflicts: string[]
}
const compareLoading = ref(false)
const compareError = ref<string | null>(null)
const compareResult = ref<CompareResult | null>(null)
let compareTimer: number | null = null

async function loadCompare() {
  const source = sourceBranch.value.trim()
  const target = targetBranch.value.trim()
  if (!openForm.value || !source || !target) { compareResult.value = null; compareError.value = null; compareLoading.value = false; return }
  compareLoading.value = true
  compareError.value = null
  try {
    compareResult.value = await fetchJson<CompareResult>(`/api/branches/compare?source=${encodeURIComponent(source)}&target=${encodeURIComponent(target)}`)
  } catch (e) {
    compareError.value = e instanceof Error ? e.message : String(e)
    compareResult.value = null
  } finally {
    compareLoading.value = false
  }
}

function scheduleCompare() {
  if (compareTimer) window.clearTimeout(compareTimer)
  compareTimer = window.setTimeout(() => { void loadCompare() }, 250)
}

watch([sourceBranch, targetBranch, openForm], () => { scheduleCompare() })

const protectedBranches = ref<string[]>([])
async function loadPolicies() {
  try { const p = await fetchJson<{ protected_branches: string[] }>('/api/settings/policies'); protectedBranches.value = p.protected_branches || [] } catch { protectedBranches.value = [] }
}
const branches = computed(() => (overview.value?.branches ?? []).map((b) => b.name))
const branchOptions = computed(() => branches.value.map((name) => ({ label: name, value: name, hint: protectedBranches.value.includes(name) ? 'Protegida' : undefined })))
const assigneeOptions = computed(() => {
  const names = new Set<string>()
  if (identityName.value) names.add(identityName.value)
  for (const pr of pullRequests.value) {
    if (pr.author) names.add(pr.author)
    if (pr.assignee) names.add(pr.assignee)
  }
  return [{ label: 'Sin asignar', value: '' }, ...Array.from(names).map((n) => ({ label: n, value: n }))]
})

function applyCreateQuery() {
  const wantsNew = route.query.new === '1'
  const source = typeof route.query.source === 'string' ? route.query.source : ''
  if (!wantsNew && !source) return
  openForm.value = true
  if (source) sourceBranch.value = source
  if (!targetBranch.value || targetBranch.value === sourceBranch.value) {
    targetBranch.value = overview.value?.current_branch && overview.value.current_branch !== sourceBranch.value
      ? overview.value.current_branch
      : ((overview.value?.branches ?? []).find(b => b.name !== sourceBranch.value)?.name || targetBranch.value || 'main')
  }
  if (!title.value.trim() && sourceBranch.value) {
    title.value = `Merge ${sourceBranch.value}`
  }
}

onMounted(() => { applyCreateQuery(); void loadPolicies() })
watch(() => [route.query.new, route.query.source, overview.value?.current_branch], applyCreateQuery)

const filtered = computed(() => {
  const query = searchQuery.value.trim().toLocaleLowerCase()
  return pullRequests.value.filter((pr) => {
    if (statusFilter.value !== 'all' && pr.status !== statusFilter.value) return false
    return (
      !query ||
      pr.title.toLocaleLowerCase().includes(query) ||
      pr.source_branch.toLocaleLowerCase().includes(query) ||
      (pr.assignee ?? '').toLocaleLowerCase().includes(query)
    )
  })
})

function statusLabel(status: string) {
  if (status === 'merged') return 'Mezclado'
  if (status === 'closed') return 'Cerrado'
  return 'Abierto'
}

function statusVariant(status: string): 'success' | 'merged' | 'muted' {
  if (status === 'merged') return 'merged'
  if (status === 'closed') return 'muted'
  return 'success'
}

function formatDate(value: string) {
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString()
}

function resetForm() {
  title.value = ''
  description.value = ''
  sourceBranch.value = ''
  targetBranch.value = overview.value?.current_branch || 'main'
  assignee.value = identityName.value ?? ''
  formError.value = null
}

async function createPr() {
  formError.value = null
  const t = title.value.trim()
  const s = sourceBranch.value.trim()
  const tg = targetBranch.value.trim()
  if (!t) { formError.value = 'El título es obligatorio.'; return }
  if (!s || !tg) { formError.value = 'Selecciona rama origen y destino.'; return }
  if (s === tg) { formError.value = 'La rama origen y destino deben ser distintas.'; return }

  busy.value = true
  try {
    await postJson<PullRequestSummary>('/api/pull-requests', {
      title: t,
      source_branch: s,
      target_branch: tg,
      description: description.value.trim(),
      assignee: assignee.value.trim() || null,
    })
    resetForm()
    openForm.value = false
    await refresh()
  } catch (cause) {
    formError.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Forge</p>
        <h1 class="text-2xl font-semibold tracking-tight">Pull requests</h1>
        <p class="mt-1 text-sm text-muted-foreground">Crea, revisa cambios, asigna responsables y mezcla con trazabilidad.</p>
      </div>
      <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20" @click="openForm = !openForm; if (openForm) resetForm()">
        <Plus class="size-4" /> Nuevo pull request
      </button>
    </div>

    <Card v-if="openForm" class="p-5">
      <h2 class="text-sm font-semibold">Nuevo pull request</h2>
      <p class="mt-1 text-xs text-muted-foreground">Valida origen/destino reales. La comparación se calcula contra el estado actual del repositorio.</p>

      <div class="mt-4 grid gap-4 md:grid-cols-2">
        <label class="block text-xs font-medium text-muted-foreground">
          <span class="mb-1.5 block">Rama origen</span>
          <Select v-model="sourceBranch" :options="branchOptions" placeholder="Selecciona rama origen" />
        </label>
        <label class="block text-xs font-medium text-muted-foreground">
          <span class="mb-1.5 block">Rama destino</span>
          <Select v-model="targetBranch" :options="branchOptions" placeholder="Selecciona rama destino" />
        </label>
      </div>

      <div v-if="openForm && sourceBranch && targetBranch" class="mt-4 rounded-lg border border-border bg-card/50 px-4 py-3">
        <div class="flex items-center justify-between gap-3">
          <p class="text-sm font-medium text-foreground">Comparación de ramas</p>
          <span v-if="compareLoading" class="text-[11px] text-muted-foreground">Comparando…</span>
        </div>

        <p v-if="compareError" class="mt-2 text-xs text-red-300">{{ compareError }}</p>

        <template v-else-if="compareResult">
          <p v-if="compareResult.merge_kind === 'up_to_date'" class="mt-2 text-sm text-amber-200">
            Sin cambios para mezclar: las ramas apuntan al mismo estado.
          </p>
          <p v-else-if="compareResult.merge_kind === 'target_ahead'" class="mt-2 text-sm text-amber-200">
            La rama destino ya contiene la rama origen. No hay cambios nuevos para proponer.
          </p>
          <p v-else-if="compareResult.merge_kind === 'missing_source' || compareResult.merge_kind === 'missing_target' || compareResult.merge_kind === 'missing_both'" class="mt-2 text-sm text-red-300">
            {{ compareResult.merge_block_reason || 'No se pudo comparar las ramas.' }}
          </p>
          <div v-else class="mt-2 space-y-2">
            <p class="text-sm text-foreground/90">
              <span class="font-medium">{{ compareResult.commits.length }}</span> commit(s) por delante,
              <span class="font-medium">{{ compareResult.files.length }}</span> archivo(s) cambiado(s)
              <span class="text-muted-foreground">(+{{ compareResult.insertions }} / -{{ compareResult.deletions }})</span>
            </p>
            <p v-if="compareResult.merge_kind === 'diverged'" class="text-xs text-amber-200">
              {{ compareResult.merge_block_reason || 'Las ramas divergieron; puede requerir resolución de conflictos.' }}
            </p>
            <div v-if="compareResult.files.length" class="max-h-44 overflow-auto rounded-md border border-border/70 bg-background/40">
              <div v-for="f in compareResult.files" :key="f.path" class="flex items-center justify-between gap-3 border-b border-border/40 px-3 py-1.5 text-xs last:border-b-0">
                <span class="min-w-0 truncate font-mono text-foreground/85">{{ f.path }}</span>
                <span class="shrink-0 text-muted-foreground">
                  <span :class="f.status === 'added' ? 'text-emerald-300' : f.status === 'deleted' ? 'text-red-300' : 'text-amber-200'">{{ f.status }}</span>
                  <span v-if="!f.binary" class="ml-2">+{{ f.additions }} -{{ f.deletions }}</span>
                </span>
              </div>
            </div>
            <div v-if="compareResult.commits.length" class="text-[11px] text-muted-foreground">
              Últimos commits: {{ compareResult.commits.slice(0,3).map(c => c.short_id + ' — ' + c.message).join(' · ') }}
            </div>
          </div>
        </template>
        <p v-else-if="!compareLoading" class="mt-2 text-xs text-muted-foreground">Selecciona origen y destino para ver cambios.</p>
      </div>

      <div class="mt-4 grid gap-4 md:grid-cols-2">
        <label class="block text-xs font-medium text-muted-foreground">
          <span class="mb-1.5 block">Responsable</span>
          <Select v-model="assignee" :options="assigneeOptions" placeholder="Asignar responsable" />
        </label>
        <label class="block text-xs font-medium text-muted-foreground">
          <span class="mb-1.5 block">Título</span>
          <input v-model="title" type="text" class="w-full rounded-lg border border-border bg-[#0f1413] px-3 py-2.5 text-sm text-foreground outline-none ring-primary/30 focus:ring-2" placeholder="Describe el cambio en una línea" />
        </label>
      </div>

      <div class="mt-4 block text-xs font-medium text-muted-foreground">
        <span class="mb-1.5 block">Descripción / documentación</span>
        <MarkdownEditor v-model="description" :rows="6" placeholder="Contexto, motivación, cómo probar, riesgos…" />
      </div>

      <p v-if="formError" class="mt-3 rounded-md border border-red-500/30 bg-red-500/[0.07] px-3 py-2 text-xs text-red-200">{{ formError }}</p>

      <div class="mt-4 flex items-center gap-3">
        <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:cursor-not-allowed disabled:opacity-50" :disabled="busy" @click="createPr">
          Crear pull request
        </button>
        <button class="rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent" @click="openForm = false">Cancelar</button>
      </div>
    </Card>

    <Card class="overflow-hidden">
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border px-5 py-4">
        <div>
          <h2 class="text-sm font-semibold">Pull requests</h2>
          <p class="mt-1 text-xs text-muted-foreground">{{ filtered.length }} visibles</p>
        </div>
        <div class="flex items-center gap-2">
          <div class="flex rounded-lg border border-border bg-[#0f1413] p-1 text-xs">
            <button v-for="opt in [{v:'all',l:'Todos'},{v:'open',l:'Abiertos'},{v:'merged',l:'Mezclados'},{v:'closed',l:'Cerrados'}]" :key="opt.v" class="rounded-md px-2.5 py-1.5 transition" :class="statusFilter === opt.v ? 'bg-primary/15 text-primary' : 'text-muted-foreground hover:text-foreground'" @click="statusFilter = opt.v as any">{{ opt.l }}</button>
          </div>
          <GitPullRequest class="size-4 text-primary" />
        </div>
      </div>

      <div v-if="!filtered.length" class="px-5 py-14 text-center">
        <GitPullRequest class="mx-auto size-7 text-muted-foreground" />
        <p class="mt-3 text-sm font-medium">{{ searchQuery || statusFilter !== 'all' ? 'No hay coincidencias' : 'No hay pull requests todavía' }}</p>
        <p class="mt-1 text-xs text-muted-foreground">{{ searchQuery || statusFilter !== 'all' ? 'Prueba otro filtro o búsqueda.' : 'Usa “Nuevo pull request” o el CLI.' }}</p>
      </div>

      <div v-else class="divide-y divide-border">
        <RouterLink v-for="pr in filtered" :key="pr.id" :to="`/pull-requests/${pr.id}`" class="flex flex-wrap items-center gap-3 px-5 py-4 hover:bg-muted/30">
          <div class="grid size-8 shrink-0 place-items-center rounded-md border border-border bg-muted text-primary">
            <GitPullRequest class="size-4" />
          </div>
          <div class="min-w-0 flex-1">
            <p class="truncate font-medium text-foreground">{{ pr.title }}</p>
            <p class="mt-1 flex flex-wrap items-center gap-1.5 text-[11px] text-muted-foreground">
              <span class="rounded bg-muted px-1.5 py-0.5 font-mono text-foreground/80">{{ pr.source_branch }}</span>
              <span aria-hidden="true">→</span>
              <span class="rounded bg-primary/10 px-1.5 py-0.5 font-mono text-primary">{{ pr.target_branch }}</span>
              <span class="text-border">·</span>
              <span>{{ pr.author }}</span>
                            <template v-if="pr.assignee">
                <span class="text-border">·</span>
                <span class="inline-flex items-center gap-1.5">responsable: <Avatar :name="pr.assignee" size="sm" /><span class="text-foreground/80">{{ pr.assignee }}</span></span>
              </template>
              <span class="text-border">·</span>
              <span>{{ formatDate(pr.created_at) }}</span>
            </p>
            <p v-if="pr.description" class="mt-1 line-clamp-2 text-xs text-muted-foreground">{{ pr.description }}</p>
          </div>
          <div class="flex items-center gap-2">
            <Badge v-if="pr.approvals?.length" variant="success">{{ pr.approvals.length }} aprobación(es)</Badge>
            <Badge :variant="statusVariant(pr.status)">{{ statusLabel(pr.status) }}</Badge>
          </div>
        </RouterLink>
      </div>
    </Card>
  </div>
</template>
