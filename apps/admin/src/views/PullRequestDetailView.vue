<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, RouterLink } from 'vue-router'
import { ArrowLeft, CheckCircle2, GitMerge, GitPullRequest, MessageSquare, Send, ShieldCheck, UserRound, Pencil, Trash2, X, Check } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Card from '@/components/ui/Card.vue'
import MarkdownEditor from '@/components/ui/MarkdownEditor.vue'
import MarkdownView from '@/components/ui/MarkdownView.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import Avatar from '@/components/ui/Avatar.vue'
import { fetchJson, postJson, type PullRequestDetail } from '@/lib/api'
import { useDashboardStore } from '@/stores/dashboard'

const route = useRoute()
const { identityName, pullRequests } = useDashboardStore()
const detail = ref<PullRequestDetail | null>(null)
const loading = ref(true)
const error = ref<string | null>(null)
const busy = ref(false)
const commentBody = ref('')
const actionMessage = ref<string | null>(null)
const assignee = ref('')
const assigneeSuggestions = ref<string[]>([])
const showApproveModal = ref(false)
const editingCommentId = ref<string | null>(null)
const editingCommentBody = ref('')
const conflictDetails = ref<Array<{path:string;base?:string|null;target?:string|null;source?:string|null;marked?:string|null;binary?:boolean}>>([])
const conflictResolutions = ref<Record<string,'source'|'target'|'base'>>({})
const showMarkersFor = ref<string | null>(null)
const protectedBranches = ref<string[]>([])
async function loadPolicies(){ try { const p = await fetchJson<{protected_branches:string[]}>('/api/policies'); protectedBranches.value=p.protected_branches||[] } catch { protectedBranches.value=[] } }

const pr = computed(() => detail.value?.pull_request ?? null)
const comparison = computed(() => detail.value?.comparison ?? null)


async function loadAssigneeSuggestions() {
  try {
    const t = await fetchJson<{ peer_aliases?: Record<string, string> }>(`/api/trust`)
    const vals = Object.values(t.peer_aliases || {}).filter(Boolean) as string[]
    try { const sess = await fetchJson<{ identity_name?: string | null }>(`/api/session`); if (sess.identity_name) vals.unshift(sess.identity_name) } catch {}
    // keep existing PR assignees too
    for (const p of pullRequests.value) { if (p.assignee) vals.push(p.assignee) }
    if (detail.value?.pull_request?.assignee) vals.push(detail.value.pull_request.assignee)
    assigneeSuggestions.value = Array.from(new Set(vals.map(v => String(v).trim()).filter(Boolean)))
  } catch { /* noop */ }
}

async function load() {
  loading.value = true
  error.value = null
  try {
    detail.value = await fetchJson<PullRequestDetail>(`/api/pull-requests/${route.params.id}`)
    assignee.value = detail.value.pull_request.assignee ?? ''
    void loadAssigneeSuggestions()
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    loading.value = false
  }
}

watch(() => route.params.id, () => { void load(); void loadPolicies() }, { immediate: true })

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
function mergeKindLabel(kind: string) {
  if (kind === 'fast_forward') return 'Fast-forward disponible'
  if (kind === 'merge_commit') return 'Mezcla de 3 vías disponible (sin conflictos)'
  if (kind === 'up_to_date') return 'Sin cambios'
  if (kind === 'diverged') return 'Conflictos o divergencia'
  if (kind === 'target_ahead') return 'Destino ya contiene origen'
  if (kind === 'missing_source' || kind === 'missing_target' || kind === 'missing_both') return 'Rama faltante'
  return kind
}

async function submitComment() {
  if (!pr.value || !commentBody.value.trim() || busy.value) return
  busy.value = true
  actionMessage.value = null
  try {
    const updated = await postJson<PullRequestDetail['pull_request']>(`/api/pull-requests/${pr.value.id}/comments`, { body: commentBody.value })
    if (detail.value) detail.value.pull_request = updated
    commentBody.value = ''
    actionMessage.value = 'Comentario guardado.'
  } catch (cause) {
    actionMessage.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    busy.value = false
  }
}

async function requestRukitoReview() {
  if (!pr.value || busy.value) return
  busy.value = true
  actionMessage.value = null
  try {
    const updated = await postJson<PullRequestDetail['pull_request']>(`/api/pull-requests/${pr.value.id}/rukito-review`, {})
    if (detail.value) detail.value.pull_request = updated
    actionMessage.value = 'Rukito publicó su review en los comentarios.'
  } catch (cause) {
    actionMessage.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    busy.value = false
  }
}

function startEditComment(c: any) {
  editingCommentId.value = c.id
  editingCommentBody.value = c.body
}

async function saveCommentEdit(commentId: string) {
  if (!pr.value) return
  const body = editingCommentBody.value.trim()
  if (!body) return
  busy.value = true
  actionMessage.value = null
  try {
    const updated = await postJson<PullRequestDetail['pull_request']>(`/api/pull-requests/${pr.value.id}/comments/${commentId}/edit`, { body })
    if (detail.value) detail.value.pull_request = updated
    editingCommentId.value = null
    editingCommentBody.value = ''
    actionMessage.value = 'Comentario actualizado.'
  } catch (cause) {
    actionMessage.value = cause instanceof Error ? cause.message : String(cause)
  } finally { busy.value = false }
}

async function deleteComment(commentId: string) {
  if (!pr.value) return
  if (!confirm('¿Eliminar este comentario?')) return
  busy.value = true
  actionMessage.value = null
  try {
    const updated = await postJson<PullRequestDetail['pull_request']>(`/api/pull-requests/${pr.value.id}/comments/${commentId}/delete`, {})
    if (detail.value) detail.value.pull_request = updated
    if (editingCommentId.value === commentId) { editingCommentId.value = null; editingCommentBody.value = '' }
    actionMessage.value = 'Comentario eliminado.'
  } catch (cause) {
    actionMessage.value = cause instanceof Error ? cause.message : String(cause)
  } finally { busy.value = false }
}

async function saveAssignee() {
  if (!pr.value || busy.value) return
  busy.value = true
  actionMessage.value = null
  try {
    const updated = await postJson<PullRequestDetail['pull_request']>(`/api/pull-requests/${pr.value.id}/assignee`, { assignee: assignee.value || null })
    if (detail.value) detail.value.pull_request = updated
    actionMessage.value = 'Responsable actualizado.'
  } catch (cause) {
    actionMessage.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    busy.value = false
  }
}

function openApproveModal() {
  showApproveModal.value = true
}

async function confirmApprove() {
  if (!pr.value || busy.value) return
  busy.value = true
  actionMessage.value = null
  try {
    const updated = await postJson<PullRequestDetail['pull_request']>(`/api/pull-requests/${pr.value.id}/approve`, {})
    if (detail.value) detail.value.pull_request = updated
    showApproveModal.value = false
    actionMessage.value = 'Aprobación registrada.'
  } catch (cause) {
    actionMessage.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    busy.value = false
  }
}

async function mergePr() {
  if (!pr.value || busy.value) return
  busy.value = true
  actionMessage.value = null
  try {
    const res = await fetch(`/api/pull-requests/${pr.value.id}/merge`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ resolutions: conflictResolutions.value }),
    })
    const text = await res.text()
    let payload: any = null
    try { payload = JSON.parse(text) } catch { payload = null }
    if (!res.ok) {
      if (res.status === 409 && payload?.details) {
        conflictDetails.value = payload.details
        // keep existing resolutions for known paths
        const next: Record<string,'source'|'target'|'base'> = {}
        for (const d of payload.details) { if (conflictResolutions.value[d.path]) next[d.path] = conflictResolutions.value[d.path] }
        conflictResolutions.value = next
        actionMessage.value = `Hay ${payload.conflicts?.length || payload.details.length} conflicto(s). Resuélvelos y vuelve a intentar el merge.`
        return
      }
      throw new Error(payload?.error || payload?.message || text || `HTTP ${res.status}`)
    }
    const updated = payload as PullRequestDetail['pull_request']
    if (detail.value) detail.value.pull_request = updated
    conflictDetails.value = []
    conflictResolutions.value = {}
    showMarkersFor.value = null
    await load()
    actionMessage.value = updated.merged_commit
      ? `Pull request mezclado. Commit: ${updated.merged_commit.slice(0, 12)}.`
      : 'Pull request mezclado.'
  } catch (cause) {
    actionMessage.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    busy.value = false
  }
}

function setResolution(path: string, side: 'source'|'target'|'base') {
  conflictResolutions.value = { ...conflictResolutions.value, [path]: side }
}
function allConflictsResolved() {
  return conflictDetails.value.length > 0 && conflictDetails.value.every(d => !!conflictResolutions.value[d.path])
}
void confirmApprove;
</script>

<template>
  <div class="space-y-6">
    <div class="space-y-3">
      <RouterLink to="/pull-requests" class="inline-flex w-fit items-center gap-2 rounded-md border border-border bg-muted px-3 py-1.5 text-xs text-foreground hover:bg-accent">
        <ArrowLeft class="size-3.5" /> Volver
      </RouterLink>
      <div>
        <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Forge</p>
        <h1 class="text-2xl font-semibold tracking-tight">Pull request</h1>
      </div>
    </div>

    <div v-if="loading" class="space-y-4">
      <Card class="p-5 space-y-3"><Skeleton class="h-5 w-2/3" /><Skeleton class="h-4 w-1/3" /><Skeleton class="h-20 w-full" /></Card>
      <Card class="p-5 space-y-3"><Skeleton class="h-4 w-40" /><Skeleton class="h-16 w-full" /></Card>
    </div>
    <div v-else-if="error" class="rounded-md border border-red-500/30 bg-red-500/[0.07] px-4 py-3 text-sm text-red-200" role="alert">{{ error }}</div>

    <template v-else-if="pr && comparison">
      <Card class="p-5">
        <div class="grid gap-6 xl:grid-cols-3">
          <div class="xl:col-span-1 min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <GitPullRequest class="size-5 text-primary" />
              <h2 class="text-lg font-semibold">{{ pr.title }}</h2>
              <Badge :variant="statusVariant(pr.status)">{{ statusLabel(pr.status) }}</Badge>
              <Badge v-if="pr.approvals.length" variant="success">{{ pr.approvals.length }} aprobación(es)</Badge>
            </div>
            <p class="mt-2 flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
              <span class="rounded bg-muted px-2 py-0.5 font-mono text-xs text-foreground/85">{{ pr.source_branch }}</span>
              <span class="text-border">→</span>
              <span class="rounded bg-primary/10 px-2 py-0.5 font-mono text-xs text-primary">{{ pr.target_branch }}</span>
              <span v-if="protectedBranches.includes(pr.target_branch)" class="rounded border border-amber-500/30 bg-amber-500/10 px-2 py-0.5 text-[10px] font-medium text-amber-200">Protegida</span>
            </p>
            <p class="mt-2 flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
              <span>{{ pr.author }}</span>
              <span class="text-border">·</span>
              <span>{{ formatDate(pr.created_at) }}</span>
            </p>
            <div v-if="pr.description" class="mt-3">
              <MarkdownView :content="pr.description" />
            </div>
            <p v-else class="mt-3 text-sm text-muted-foreground">Sin descripción.</p>
            <div class="mt-4 rounded-lg border border-border bg-muted/40 px-4 py-3 text-xs">
              <p class="font-medium text-foreground">{{ mergeKindLabel(comparison.merge_kind) }}</p>
              <p class="mt-1 text-muted-foreground">{{ comparison.ahead_by }} commit(s) por delante · {{ comparison.behind_by }} por detrás</p>
              <p v-if="pr.merged_commit" class="mt-1 font-mono text-emerald-300">commit: {{ pr.merged_commit.slice(0, 12) }}</p>
              <p v-if="pr.merged_by" class="mt-1 text-muted-foreground">mezclado por {{ pr.merged_by }}</p>
            </div>
          </div>

          <div class="xl:col-span-1 xl:border-l xl:border-border/60 xl:pl-6">
            <div class="h-full">
              <div class="flex items-center gap-2">
                <UserRound class="size-4 text-primary" />
                <h3 class="text-sm font-semibold">Responsable</h3>
              </div>
              <p class="mt-1 text-xs text-muted-foreground">Asigna quién da seguimiento o ejecuta la mezcla.</p>
              <div v-if="pr.assignee" class="mt-4 inline-flex items-center gap-2 rounded-md border border-border bg-muted/40 px-3 py-2 text-sm">
                <Avatar :name="pr.assignee" size="md" />
                <span class="text-foreground">{{ pr.assignee }}</span>
              </div>
              <p v-else class="mt-4 text-sm text-muted-foreground">Sin responsable.</p>
              <div class="mt-3">
                <input v-model="assignee" list="pr-assignee-suggestions" type="text" class="w-full rounded-lg border border-border bg-[#0f1413] px-3 py-2.5 text-sm text-foreground outline-none ring-primary/30 focus:ring-2" placeholder="Escribe o selecciona responsable" />
                <datalist id="pr-assignee-suggestions">
                  <option v-for="name in assigneeSuggestions" :key="name" :value="name" />
                </datalist>
              </div>
              <div class="mt-3 flex justify-end">
                <button class="rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent disabled:opacity-50" :disabled="busy" @click="saveAssignee">Guardar responsable</button>
              </div>
            </div>
          </div>

          <div class="xl:col-span-1 xl:border-l xl:border-border/60 xl:pl-6">
            <div class="h-full">
              <div class="flex items-center gap-2">
                <ShieldCheck class="size-4 text-primary" />
                <h3 class="text-sm font-semibold">Aprobaciones</h3>
              </div>
              <p class="mt-1 text-xs text-muted-foreground">Registra aprobaciones reales antes de mezclar.</p>
              <div class="mt-4 space-y-2">
                <div v-if="!pr.approvals.length" class="text-sm text-muted-foreground">Sin aprobaciones todavía.</div>
                <div v-for="a in pr.approvals" :key="a.author + a.created_at" class="flex items-center justify-between rounded-md border border-border bg-muted/30 px-3 py-2 text-sm">
                  <span class="inline-flex items-center gap-2 text-foreground"><Avatar :name="a.author" size="sm" />{{ a.author }}</span>
                  <span class="text-xs text-muted-foreground">{{ formatDate(a.created_at) }}</span>
                </div>
              </div>
              <div class="mt-4 flex justify-end">
                <button class="inline-flex items-center gap-2 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-sm font-medium text-emerald-200 hover:bg-emerald-500/20 disabled:opacity-50" :disabled="busy || pr.status !== 'open'" @click="openApproveModal">
                  <CheckCircle2 class="size-4" /> Aprobar
                </button>
              </div>
            </div>
          </div>
        </div>
      </Card>

      <Card v-if="!['target_ahead','up_to_date'].includes(comparison.merge_kind as string)" class="p-5">
        <div class="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 class="text-sm font-semibold">Mezcla</h3>
            <p class="mt-1 text-xs text-muted-foreground">
              {{ comparison.can_merge
                ? (comparison.merge_kind === 'fast_forward'
                  ? 'Fast-forward real: mueve la referencia de la rama destino al commit de origen.'
                  : 'Mezcla de 3 vias real: crea un commit de merge con dos padres y actualiza la rama destino.')
                : (comparison.merge_block_reason || 'No disponible.') }}
            </p>
            <p v-if="comparison.conflicts.length" class="mt-2 text-xs text-red-200">Conflictos detectados: {{ comparison.conflicts.join(', ') }}</p>
          </div>
          <button
            class="inline-flex items-center gap-2 rounded-md border px-3 py-2 text-sm font-medium transition-colors"
            :class="((comparison.can_merge || conflictDetails.length) && !busy) ? 'border-emerald-500/40 bg-emerald-500/10 text-emerald-200 hover:bg-emerald-500/20' : 'cursor-not-allowed border-border bg-muted text-muted-foreground'"
            :disabled="busy || (pr?.status !== 'open') || comparison.merge_kind === 'up_to_date' || (conflictDetails.length > 0 && !allConflictsResolved())"
            @click="mergePr"
          >
            <GitMerge class="size-4" />
            {{ conflictDetails.length ? 'Aplicar resolución y mezclar' : (comparison.merge_kind === 'merge_commit' ? 'Mezclar (3 vias)' : 'Mezclar (fast-forward)') }}
          </button>
        </div>
        <p v-if="actionMessage" class="mt-3 rounded-md border border-border bg-muted/40 px-3 py-2 text-xs text-foreground">{{ actionMessage }}</p>
      </Card>

      <Card v-if="conflictDetails.length" class="overflow-hidden border-amber-500/30">
        <div class="border-b border-amber-500/20 bg-amber-500/5 px-5 py-4">
          <h3 class="text-sm font-semibold text-amber-100">Resolver conflictos</h3>
          <p class="mt-1 text-xs text-amber-200/80">Elige que version conservar por archivo. Tambien puedes ver las marcas de conflicto (<<<<<<< ======= >>>>>>>).</p>
        </div>
        <div class="divide-y divide-border">
          <div v-for="c in conflictDetails" :key="c.path" class="px-5 py-4 space-y-3">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div class="min-w-0">
                <p class="truncate font-mono text-xs text-foreground/90">{{ c.path }}</p>
                <p class="mt-1 text-[11px] text-muted-foreground">{{ c.binary ? 'Conflicto binario: elige una version.' : 'Conflicto de contenido (texto).' }}</p>
              </div>
              <div class="flex flex-wrap items-center gap-2">
                <button class="rounded-md border px-2.5 py-1.5 text-xs" :class="conflictResolutions[c.path]==='target' ? 'border-primary/40 bg-primary/10 text-primary' : 'border-border bg-muted text-muted-foreground hover:text-foreground'" @click="setResolution(c.path,'target')">Conservar destino</button>
                <button class="rounded-md border px-2.5 py-1.5 text-xs" :class="conflictResolutions[c.path]==='source' ? 'border-primary/40 bg-primary/10 text-primary' : 'border-border bg-muted text-muted-foreground hover:text-foreground'" @click="setResolution(c.path,'source')">Conservar origen</button>
                <button v-if="c.base !== undefined" class="rounded-md border px-2.5 py-1.5 text-xs" :class="conflictResolutions[c.path]==='base' ? 'border-primary/40 bg-primary/10 text-primary' : 'border-border bg-muted text-muted-foreground hover:text-foreground'" @click="setResolution(c.path,'base')">Base</button>
                <button v-if="c.marked" class="rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs text-muted-foreground hover:text-foreground" @click="showMarkersFor = showMarkersFor===c.path ? null : c.path">{{ showMarkersFor===c.path ? 'Ocultar marcas' : 'Ver marcas' }}</button>
              </div>
            </div>
            <div v-if="conflictResolutions[c.path]" class="text-[11px] text-emerald-300">Resolucion: {{ conflictResolutions[c.path] === 'target' ? 'destino' : conflictResolutions[c.path] === 'source' ? 'origen' : 'base' }}</div>
            <pre v-if="showMarkersFor===c.path && c.marked" class="overflow-auto rounded-md border border-border bg-[#0f1413] p-3 text-[11px] leading-5 text-foreground/90 whitespace-pre-wrap">{{ c.marked }}</pre>
          </div>
        </div>
      </Card>

      <Card class="overflow-hidden">
        <div class="border-b border-border px-5 py-4">
          <h3 class="text-sm font-semibold">Cambios detectados</h3>
          <p class="mt-1 text-xs text-muted-foreground">
            {{ comparison.files.length }} archivo(s) · <span class="text-emerald-300">+{{ comparison.insertions }}</span> · <span class="text-red-300">-{{ comparison.deletions }}</span>
            <span v-if="comparison.truncated" class="ml-2 text-amber-200">(resultado truncado)</span>
          </p>
        </div>
        <div v-if="!comparison.files.length" class="px-5 py-8 text-sm text-muted-foreground">No hay diferencias entre origen y destino.</div>
        <div v-else class="divide-y divide-border">
          <div v-for="file in comparison.files" :key="file.path" class="px-5 py-4">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div class="flex items-center gap-2 min-w-0">
                <Badge :variant="file.status === 'added' ? 'success' : file.status === 'deleted' ? 'warning' : 'muted'">{{ file.status }}</Badge>
                <span class="truncate font-mono text-xs text-foreground/90">{{ file.path }}</span>
              </div>
              <div class="text-[11px] text-muted-foreground">
                <span class="text-emerald-300">+{{ file.additions }}</span>
                <span class="mx-1">/</span>
                <span class="text-red-300">-{{ file.deletions }}</span>
                <span v-if="file.binary" class="ml-2">(binario)</span>
              </div>
            </div>
            <pre v-if="file.diff" class="mt-3 overflow-auto rounded-md border border-border bg-[#0a0f0e] p-3 text-[11px] leading-relaxed text-muted-foreground whitespace-pre-wrap">{{ file.diff }}</pre>
          </div>
        </div>
      </Card>

      <Card class="overflow-hidden">
        <div class="border-b border-border px-5 py-4">
          <div class="flex flex-wrap items-center justify-between gap-3">
            <div>
              <div class="flex items-center gap-2">
                <MessageSquare class="size-4 text-primary" />
                <h3 class="text-sm font-semibold">Comentarios</h3>
              </div>
              <p class="mt-1 text-xs text-muted-foreground">Documenta decisiones, aprobación y resultado de la mezcla. Rukito puede comentar automáticamente cuando está activo.</p>
            </div>
            <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-xs font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy || !pr" @click="requestRukitoReview">🤖 Pedir review a Rukito</button>
          </div>
        </div>
        <div v-if="!pr.comments.length" class="px-5 py-8 text-sm text-muted-foreground">Sin comentarios todavía.</div>
        <div v-else class="divide-y divide-border">
          <div v-for="comment in pr.comments" :key="comment.id" class="px-5 py-4 group">
            <div class="flex items-center justify-between gap-3">
              <p class="text-xs text-muted-foreground"><span class="font-medium text-foreground">{{ comment.author }}</span> · {{ formatDate(comment.created_at) }} <span v-if="(comment as any).updated_at" class="text-muted-foreground/70">(editado)</span></p>
              <div class="flex items-center gap-1 opacity-70 group-hover:opacity-100">
                <button class="rounded p-1.5 text-muted-foreground hover:bg-accent hover:text-foreground" title="Editar" @click="startEditComment(comment)"><Pencil class="size-3.5" /></button>
                <button class="rounded p-1.5 text-muted-foreground hover:bg-red-500/10 hover:text-red-300" title="Eliminar" @click="deleteComment(comment.id)"><Trash2 class="size-3.5" /></button>
              </div>
            </div>
            <div v-if="editingCommentId === comment.id" class="mt-3 space-y-2">
              <MarkdownEditor v-model="editingCommentBody" :rows="4" />
              <div class="flex items-center gap-2">
                <button class="inline-flex items-center gap-1.5 rounded-md border border-primary/40 bg-primary/10 px-2.5 py-1.5 text-xs text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy" @click="saveCommentEdit(comment.id)"><Check class="size-3.5" /> Guardar</button>
                <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs hover:bg-accent" @click="editingCommentId=null"><X class="size-3.5" /> Cancelar</button>
              </div>
            </div>
            <div v-else class="mt-2">
              <MarkdownView :content="comment.body" />
            </div>
          </div>
        </div>
        <div class="border-t border-border px-5 py-4">
          <div class="mb-2 block text-xs font-medium text-muted-foreground">Nuevo comentario</div>
          <MarkdownEditor v-model="commentBody" :rows="5" placeholder="Documenta el cambio, la decisión o el resultado de la revisión…" />
          <div class="mt-3 flex justify-end">
            <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:cursor-not-allowed disabled:opacity-50" :disabled="busy || !commentBody.trim()" @click="submitComment">
              <Send class="size-4" /> Comentar
            </button>
          </div>
        </div>
      </Card>
  </template>

    <div v-if="showApproveModal" class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" role="dialog" aria-modal="true" aria-label="Confirmar aprobación" @click.self="showApproveModal = false">
      <div class="w-full max-w-md rounded-xl border border-border bg-[#111615] p-5 shadow-2xl">
        <div class="flex items-start gap-3">
          <div class="grid size-10 shrink-0 place-items-center rounded-lg border border-emerald-500/30 bg-emerald-500/10 text-emerald-300">
            <ShieldCheck class="size-5" />
          </div>
          <div>
            <h3 class="text-base font-semibold text-foreground">Confirmar aprobación</h3>
            <p class="mt-1 text-sm text-muted-foreground">
              Vas a aprobar este pull request como <span class="font-medium text-foreground">{{ identityName || 'tu usuario' }}</span>. Esta acción quedará registrada en la actividad.
            </p>
          </div>
        </div>
        <div class="mt-5 flex items-center justify-end gap-3">
          <button class="rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent" @click="showApproveModal = false">Cancelar</button>
          <button class="inline-flex items-center gap-2 rounded-md border border-emerald-500/40 bg-emerald-500/10 px-3 py-2 text-sm font-medium text-emerald-200 hover:bg-emerald-500/20 disabled:opacity-50" :disabled="busy" @click="confirmApprove">
            <CheckCircle2 class="size-4" /> Confirmar aprobación
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
