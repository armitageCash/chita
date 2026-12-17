<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useRoute, RouterLink } from 'vue-router'
import { ArrowLeft, Send, Pencil, Trash2, X, Check } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Card from '@/components/ui/Card.vue'
import MarkdownEditor from '@/components/ui/MarkdownEditor.vue'
import MarkdownView from '@/components/ui/MarkdownView.vue'
import TagInput from '@/components/ui/TagInput.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import Avatar from '@/components/ui/Avatar.vue'
import { fetchJson, postJson, type IssueSummary } from '@/lib/api'
import { useDashboardStore } from '@/stores/dashboard'

const route = useRoute()
const { refresh } = useDashboardStore()
const issue = ref<IssueSummary | null>(null)
const loading = ref(true)
const error = ref<string | null>(null)
const comment = ref('')
const busy = ref(false)
const assigneeInput = ref('')
const assigneeSuggestions = ref<string[]>([])
const labels = ref<string[]>([])
const editMode = ref(false)
const editTitle = ref('')
const editBody = ref('')
const editingCommentId = ref<string | null>(null)
const editingCommentBody = ref('')

function id() { return String(route.params.id ?? '') }

async function loadAssigneeSuggestions() {
  try {
    const t = await fetchJson<{ peer_aliases?: Record<string, string> }>('/api/trust')
    const vals = Object.values(t.peer_aliases || {}).filter(Boolean) as string[]
    try { const s = await fetchJson<{ identity_name?: string | null }>('/api/session'); if (s.identity_name) vals.unshift(s.identity_name) } catch {}
    assigneeSuggestions.value = Array.from(new Set(vals.map(v => v.trim()).filter(Boolean)))
  } catch { /* noop */ }
}

async function load() {
  loading.value = true
  error.value = null
  try {
    issue.value = await fetchJson<IssueSummary>(`/api/issues/${id()}`)
    assigneeInput.value = issue.value.assignee ?? ''
    labels.value = [...issue.value.labels]
    editTitle.value = issue.value.title
    editBody.value = issue.value.body
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    loading.value = false
  }
}

async function saveEdit() {
  if (!issue.value) return
  busy.value = true
  try {
    issue.value = await postJson<IssueSummary>(`/api/issues/${issue.value.id}`, { title: editTitle.value, body: editBody.value })
    editMode.value = false
    await refresh()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

async function addComment() {
  const body = comment.value.trim()
  if (!body || !issue.value) return
  busy.value = true
  try {
    issue.value = await postJson<IssueSummary>(`/api/issues/${issue.value.id}/comments`, { body })
    comment.value = ''
    await refresh()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

function startEditComment(c: any) {
  editingCommentId.value = c.id
  editingCommentBody.value = c.body
}

async function saveCommentEdit(commentId: string) {
  if (!issue.value) return
  const body = editingCommentBody.value.trim()
  if (!body) return
  busy.value = true
  try {
    issue.value = await postJson<IssueSummary>(`/api/issues/${issue.value.id}/comments/${commentId}/edit`, { body })
    editingCommentId.value = null
    editingCommentBody.value = ''
    await refresh()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

async function deleteComment(commentId: string) {
  if (!issue.value) return
  if (!confirm('¿Eliminar este comentario?')) return
  busy.value = true
  try {
    issue.value = await postJson<IssueSummary>(`/api/issues/${issue.value.id}/comments/${commentId}/delete`, {})
    if (editingCommentId.value === commentId) { editingCommentId.value = null; editingCommentBody.value = '' }
    await refresh()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

async function closeIssue() {
  if (!issue.value) return
  busy.value = true
  try { issue.value = await postJson<IssueSummary>(`/api/issues/${issue.value.id}/close`, {}); await refresh() }
  catch (e) { error.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

async function reopenIssue() {
  if (!issue.value) return
  busy.value = true
  try { issue.value = await postJson<IssueSummary>(`/api/issues/${issue.value.id}/reopen`, {}); await refresh() }
  catch (e) { error.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

async function saveAssignee() {
  if (!issue.value) return
  busy.value = true
  try { issue.value = await postJson<IssueSummary>(`/api/issues/${issue.value.id}/assignee`, { assignee: assigneeInput.value.trim() || null }); await refresh() }
  catch (e) { error.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

async function saveLabels() {
  if (!issue.value) return
  busy.value = true
  try { issue.value = await postJson<IssueSummary>(`/api/issues/${issue.value.id}/labels`, { labels: labels.value }); labels.value = [...issue.value.labels]; await refresh() }
  catch (e) { error.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

function formatDate(value: string) {
  const d = new Date(value)
  return Number.isNaN(d.getTime()) ? value : d.toLocaleString()
}

onMounted(async () => { await Promise.all([load(), loadAssigneeSuggestions()]) })
</script>

<template>
  <div class="space-y-6">
    <div class="flex items-center gap-3">
      <RouterLink to="/issues" class="inline-flex items-center gap-2 rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent">
        <ArrowLeft class="size-4" /> Volver
      </RouterLink>
    </div>

    <p v-if="error" class="rounded-md border border-red-500/30 bg-red-500/[0.07] px-3 py-2 text-xs text-red-200">{{ error }}</p>
    <div v-if="loading" class="space-y-4">
      <Card class="p-5 space-y-3"><Skeleton class="h-5 w-2/3" /><Skeleton class="h-4 w-1/3" /><Skeleton class="h-24 w-full" /></Card>
      <Card class="p-5 space-y-3"><Skeleton class="h-4 w-32" /><Skeleton class="h-16 w-full" /></Card>
    </div>

    <template v-if="issue">
      <div class="flex flex-wrap items-start justify-between gap-4">
        <div>
          <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Issue</p>
          <h1 class="text-2xl font-semibold tracking-tight">{{ issue.title }}</h1>
          <p class="mt-1 text-sm text-muted-foreground">#{{ issue.id.slice(0, 8) }} · {{ issue.author }} · {{ formatDate(issue.created_at) }}</p>
        </div>
        <div class="flex items-center gap-2">
          <Badge :variant="issue.status === 'closed' ? 'muted' : 'success'">{{ issue.status === 'closed' ? 'Cerrado' : 'Abierto' }}</Badge>
          <button v-if="issue.status === 'open'" class="rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent disabled:opacity-50" :disabled="busy" @click="closeIssue">Cerrar issue</button>
          <button v-else class="rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy" @click="reopenIssue">Reabrir issue</button>
        </div>
      </div>

      <div class="grid gap-6 lg:grid-cols-[2fr_1fr]">
        <div class="space-y-6">
          <Card class="p-5">
            <div class="flex items-center justify-between gap-3">
              <h2 class="text-sm font-semibold">Descripcion</h2>
              <button class="rounded-md border border-border bg-muted px-3 py-1.5 text-xs text-foreground hover:bg-accent" @click="editMode = !editMode; if(editMode && issue){ editTitle = issue.title; editBody = issue.body }">{{ editMode ? 'Cancelar' : 'Editar' }}</button>
            </div>
            <div v-if="editMode" class="mt-3 space-y-3">
              <label class="block text-xs font-medium text-muted-foreground">
                <span class="mb-1.5 block">Titulo</span>
                <input v-model="editTitle" type="text" class="w-full rounded-lg border border-border bg-[#0f1413] px-3 py-2.5 text-sm text-foreground outline-none ring-primary/30 focus:ring-2" />
              </label>
              <div class="block text-xs font-medium text-muted-foreground">
                <span class="mb-1.5 block">Body</span>
                <MarkdownEditor v-model="editBody" :rows="8" placeholder="Descripción en Markdown…" />
              </div>
              <button class="rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy" @click="saveEdit">Guardar cambios</button>
            </div>
            <div v-else class="mt-3">
              <MarkdownView :content="issue.body || ''" />
            </div>
          </Card>

          <Card class="overflow-hidden">
            <div class="border-b border-border px-5 py-4">
              <h2 class="text-sm font-semibold">Comentarios</h2>
              <p class="mt-1 text-xs text-muted-foreground">{{ issue.comments.length }} comentarios</p>
            </div>
            <div v-if="!issue.comments.length" class="px-5 py-8 text-sm text-muted-foreground">No hay comentarios.</div>
                        <div v-else class="divide-y divide-border">
              <div v-for="c in issue.comments" :key="c.id" class="px-5 py-4 group">
                <div class="flex items-center justify-between gap-3">
                  <div class="flex items-center gap-2 text-xs text-muted-foreground">
                    <Avatar :name="c.author" size="sm" />
                    <span class="font-medium text-foreground">{{ c.author }}</span>
                    <span>·</span>
                    <span>{{ formatDate(c.created_at) }}</span>
                    <span v-if="(c as any).updated_at" class="text-muted-foreground/70">(editado)</span>
                  </div>
                  <div class="flex items-center gap-1 opacity-70 group-hover:opacity-100">
                    <button class="rounded p-1.5 text-muted-foreground hover:bg-accent hover:text-foreground" title="Editar" @click="startEditComment(c)"><Pencil class="size-3.5" /></button>
                    <button class="rounded p-1.5 text-muted-foreground hover:bg-red-500/10 hover:text-red-300" title="Eliminar" @click="deleteComment(c.id)"><Trash2 class="size-3.5" /></button>
                  </div>
                </div>
                <div v-if="editingCommentId === c.id" class="mt-3 space-y-2">
                  <MarkdownEditor v-model="editingCommentBody" :rows="4" />
                  <div class="flex items-center gap-2">
                    <button class="inline-flex items-center gap-1.5 rounded-md border border-primary/40 bg-primary/10 px-2.5 py-1.5 text-xs text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy" @click="saveCommentEdit(c.id)"><Check class="size-3.5" /> Guardar</button>
                    <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs hover:bg-accent" @click="editingCommentId=null"><X class="size-3.5" /> Cancelar</button>
                  </div>
                </div>
                <div v-else class="mt-2">
                  <MarkdownView :content="c.body" />
                </div>
              </div>
            </div>
            <div v-if="issue.status === 'open'" class="border-t border-border p-5">
              <div class="block text-xs font-medium text-muted-foreground">
                <span class="mb-1.5 block">Agregar comentario</span>
                <MarkdownEditor v-model="comment" :rows="4" placeholder="Escribe un comentario en Markdown…" />
              </div>
              <div class="mt-3">
                <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy || !comment.trim()" @click="addComment">
                  <Send class="size-4" /> Comentar
                </button>
              </div>
            </div>
          </Card>
        </div>

        <div class="space-y-6">
          <Card class="p-5">
            <h2 class="text-sm font-semibold">Asignacion</h2>
            <div v-if="issue.assignee" class="mt-3 inline-flex items-center gap-2 rounded-md border border-border bg-muted/40 px-3 py-2 text-sm">
              <Avatar :name="issue.assignee" size="md" />
              <span class="text-foreground">{{ issue.assignee }}</span>
            </div>
            <p v-else class="mt-3 text-sm text-muted-foreground">Sin responsable.</p>
            <label class="mt-3 block text-xs font-medium text-muted-foreground">
              <span class="mb-1.5 block">Responsable</span>
              <input v-model="assigneeInput" list="issue-assignee-suggestions" type="text" class="w-full rounded-lg border border-border bg-[#0f1413] px-3 py-2.5 text-sm text-foreground outline-none ring-primary/30 focus:ring-2" placeholder="nombre (vacio = sin asignar)" />
              <datalist id="issue-assignee-suggestions">
                <option v-for="name in assigneeSuggestions" :key="name" :value="name" />
              </datalist>
            </label>
            <button class="mt-3 rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent disabled:opacity-50" :disabled="busy" @click="saveAssignee">Guardar responsable</button>
          </Card>

          <Card class="p-5">
            <h2 class="text-sm font-semibold">Labels</h2>
            <div v-if="issue.labels.length" class="mt-3 flex flex-wrap gap-2">
              <span v-for="label in issue.labels" :key="label" class="inline-flex items-center gap-1.5 rounded-md border border-primary/20 bg-primary/10 px-2 py-1 text-[11px] text-primary">{{ label }}</span>
            </div>
            <p v-else class="mt-3 text-xs text-muted-foreground">Sin labels.</p>
            <div class="mt-3 block text-xs font-medium text-muted-foreground">
              <span class="mb-1.5 block">Editar labels</span>
              <TagInput v-model="labels" placeholder="bug, ui, docs…" />
              <p class="mt-1.5 text-[11px] text-muted-foreground/70">Enter o coma para agregar.</p>
            </div>
            <button class="mt-3 rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent disabled:opacity-50" :disabled="busy" @click="saveLabels">Guardar labels</button>
          </Card>
        </div>
      </div>
    </template>
  </div>
</template>
