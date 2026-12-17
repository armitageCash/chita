<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Archive, ArchiveRestore, Copy, FolderOpen, Plus, Trash2 } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import { useDashboardStore } from '@/stores/dashboard'

type WorkspaceRepo = { name: string; path: string; archived: boolean; added_at: string; last_opened_at?: string | null }

const { overview } = useDashboardStore()
const repos = ref<WorkspaceRepo[]>([])
const loading = ref(true)
const busy = ref(false)
const error = ref<string | null>(null)
const pathInput = ref('')
const nameInput = ref('')

const currentPath = computed(() => (overview.value?.repository_path ?? '').toLowerCase())

async function fetchJson<T>(url: string): Promise<T> {
  const r = await fetch(url, { credentials: 'same-origin' })
  if (!r.ok) throw new Error(await r.text())
  return (await r.json()) as T
}
async function postJson<T>(url: string, body: unknown): Promise<T> {
  const r = await fetch(url, { method: 'POST', credentials: 'same-origin', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
  if (!r.ok) throw new Error(await r.text())
  return (await r.json()) as T
}

async function load() {
  loading.value = true
  error.value = null
  try { repos.value = await fetchJson<WorkspaceRepo[]>('/api/workspace/repos') }
  catch (e) { error.value = e instanceof Error ? e.message : String(e) }
  finally { loading.value = false }
}

async function addRepo() {
  const p = pathInput.value.trim()
  if (!p) return
  busy.value = true
  error.value = null
  try {
    await postJson('/api/workspace/repos', { path: p, name: nameInput.value.trim() || null })
    pathInput.value = ''; nameInput.value = ''
    await load()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
  finally { busy.value = false }
}

async function setArchived(path: string, archived: boolean) {
  busy.value = true
  try { await postJson(archived ? '/api/workspace/archive' : '/api/workspace/unarchive', { path }); await load() }
  catch (e) { error.value = e instanceof Error ? e.message : String(e) }
  finally { busy.value = false }
}

async function removeRepo(path: string) {
  busy.value = true
  try { await postJson('/api/workspace/remove', { path }); await load() }
  catch (e) { error.value = e instanceof Error ? e.message : String(e) }
  finally { busy.value = false }
}

async function copyCommand(path: string) {
  const cmd = `chita --dashboard --repo "${path}"`
  try { await navigator.clipboard.writeText(cmd) } catch { /* noop */ }
}

function formatDate(v: string) { const d = new Date(v); return Number.isNaN(d.getTime()) ? v : d.toLocaleString() }

const active = computed(() => repos.value.filter(r => !r.archived))
const archived = computed(() => repos.value.filter(r => r.archived))

onMounted(load)
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Organización</p>
        <h1 class="text-2xl font-semibold tracking-tight">Repositorios</h1>
        <p class="mt-1 text-sm text-muted-foreground">Gestiona los repositorios del workspace local (abrir, archivar, registrar).</p>
      </div>
      <Button variant="outline" size="sm" @click="load">Actualizar</Button>
    </div>

    <p v-if="error" class="rounded-md border border-red-400/20 bg-red-400/10 px-4 py-3 text-sm text-red-300">{{ error }}</p>

    <Card class="p-5">
      <h2 class="text-sm font-semibold">Registrar repositorio</h2>
      <p class="mt-1 text-xs text-muted-foreground">Agrega un repo Chita existente (ruta local). El dashboard actual administra un repo a la vez; “Abrir” copia el comando para lanzarlo.</p>
      <div class="mt-4 grid gap-3 md:grid-cols-[1fr_220px_auto]">
        <input v-model="pathInput" type="text" placeholder="C:\ruta\al\repo" class="w-full rounded-lg border border-border bg-[#0f1413] px-3 py-2.5 text-sm text-foreground outline-none ring-primary/30 focus:ring-2" />
        <input v-model="nameInput" type="text" placeholder="Nombre (opcional)" class="w-full rounded-lg border border-border bg-[#0f1413] px-3 py-2.5 text-sm text-foreground outline-none ring-primary/30 focus:ring-2" />
        <button class="inline-flex items-center justify-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2.5 text-sm font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy || !pathInput.trim()" @click="addRepo">
          <Plus class="size-4" /> Agregar
        </button>
      </div>
    </Card>

    <Card class="overflow-hidden">
      <div class="border-b border-border px-5 py-4">
        <h2 class="text-sm font-semibold">Repositorios activos</h2>
        <p class="mt-1 text-xs text-muted-foreground">{{ active.length }} repos</p>
      </div>
      <div v-if="loading" class="space-y-3 px-5 py-5">
        <div v-for="n in 3" :key="n" class="flex items-center gap-3"><Skeleton class="h-10 w-10" /><div class="flex-1 space-y-2"><Skeleton class="h-4 w-40" /><Skeleton class="h-3 w-72" /></div></div>
      </div>
      <div v-else-if="!active.length" class="px-5 py-10 text-sm text-muted-foreground">No hay repos registrados. Agrega uno arriba.</div>
      <div v-else class="divide-y divide-border">
        <div v-for="repo in active" :key="repo.path" class="flex flex-wrap items-center gap-3 px-5 py-4">
          <div class="grid size-9 shrink-0 place-items-center rounded-md border border-border bg-muted text-primary"><FolderOpen class="size-4" /></div>
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-2">
              <p class="text-sm font-medium text-foreground">{{ repo.name }}</p>
              <Badge v-if="currentPath && repo.path.toLowerCase() === currentPath" variant="success">Actual</Badge>
            </div>
            <p class="mt-1 truncate font-mono text-[11px] text-muted-foreground">{{ repo.path }}</p>
            <p class="mt-1 text-[11px] text-muted-foreground">Agregado {{ formatDate(repo.added_at) }}</p>
          </div>
          <div class="flex flex-wrap items-center gap-2">
            <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs hover:bg-accent" @click="copyCommand(repo.path)"><Copy class="size-3.5" /> Copiar abrir</button>
            <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs hover:bg-accent" @click="setArchived(repo.path, true)"><Archive class="size-3.5" /> Archivar</button>
            <button class="inline-flex items-center gap-1.5 rounded-md border border-red-400/30 bg-red-400/10 px-2.5 py-1.5 text-xs text-red-300 hover:bg-red-400/20" @click="removeRepo(repo.path)"><Trash2 class="size-3.5" /></button>
          </div>
        </div>
      </div>
    </Card>

    <Card v-if="archived.length" class="overflow-hidden">
      <div class="border-b border-border px-5 py-4">
        <h2 class="text-sm font-semibold">Archivados</h2>
      </div>
      <div class="divide-y divide-border">
        <div v-for="repo in archived" :key="repo.path" class="flex flex-wrap items-center gap-3 px-5 py-4 opacity-80">
          <div class="min-w-0 flex-1">
            <p class="text-sm font-medium text-foreground">{{ repo.name }}</p>
            <p class="mt-1 truncate font-mono text-[11px] text-muted-foreground">{{ repo.path }}</p>
          </div>
          <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs hover:bg-accent" @click="setArchived(repo.path, false)"><ArchiveRestore class="size-3.5" /> Restaurar</button>
          <button class="inline-flex items-center gap-1.5 rounded-md border border-red-400/30 bg-red-400/10 px-2.5 py-1.5 text-xs text-red-300 hover:bg-red-400/20" @click="removeRepo(repo.path)"><Trash2 class="size-3.5" /></button>
        </div>
      </div>
    </Card>
  </div>
</template>
