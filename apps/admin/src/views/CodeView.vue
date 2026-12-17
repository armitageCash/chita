<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { RouterLink, useRoute, useRouter, type LocationQueryRaw } from 'vue-router'
import { ChevronRight, File, Folder, RotateCcw } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import { fetchJson, type BlobPreview, type TreeEntrySummary, type TreeListing } from '@/lib/api'
import { useDashboardStore } from '@/stores/dashboard'

const { overview, searchQuery } = useDashboardStore()
const route = useRoute()
const router = useRouter()
const initialRevision = typeof route.query.revision === 'string' ? route.query.revision : 'HEAD'
const selectedRevision = ref(initialRevision)
const currentPath = ref('')
const entries = ref<TreeEntrySummary[]>([])
const preview = ref<BlobPreview | null>(null)
const loading = ref(false)
const error = ref<string | null>(null)
const breadcrumbs = computed(() => currentPath.value.split('/').filter(Boolean))
const filteredEntries = computed(() => {
  const query = searchQuery.value.trim().toLocaleLowerCase()
  return entries.value.filter((entry) => !query || entry.name.toLocaleLowerCase().includes(query))
})

async function loadDirectory(path = currentPath.value) {
  currentPath.value = path
  preview.value = null
  error.value = null
  updateLocation(path)
  if (!overview.value?.commits.length) {
    entries.value = []
    return
  }

  loading.value = true
  try {
    const query = new URLSearchParams({ revision: selectedRevision.value, path })
    const tree = await fetchJson<TreeListing>(`/api/tree?${query}`)
    entries.value = tree.entries
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : 'No se pudieron cargar los archivos del repositorio'
    entries.value = []
  } finally {
    loading.value = false
  }
}

async function openEntry(entry: TreeEntrySummary) {
  if (entry.kind === 'directory') {
    await loadDirectory(entry.path)
    return
  }

  await openFile(entry.path)
}

async function openFile(path: string) {
  currentPath.value = path.split('/').slice(0, -1).join('/')
  loading.value = true
  error.value = null
  try {
    updateLocation(path, true)
    const query = new URLSearchParams({ revision: selectedRevision.value, path })
    preview.value = await fetchJson<BlobPreview>(`/api/blob?${query}`)
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : 'No se pudo cargar la vista previa del archivo'
  } finally {
    loading.value = false
  }
}

function updateLocation(path: string, file = false) {
  const query: LocationQueryRaw = { ...route.query, revision: selectedRevision.value }
  if (path) query.path = path
  else delete query.path
  if (file) query.file = 'true'
  else delete query.file
  void router.replace({ query })
}

function goToBreadcrumb(index: number) {
  void loadDirectory(breadcrumbs.value.slice(0, index + 1).join('/'))
}

watch(selectedRevision, () => {
  void loadDirectory('')
})

watch(() => route.query.revision, (revision) => {
  const nextRevision = typeof revision === 'string' ? revision : 'HEAD'
  if (nextRevision !== selectedRevision.value) selectedRevision.value = nextRevision
})

watch(() => overview.value?.current_branch, (branch) => {
  if (branch && selectedRevision.value === 'HEAD') {
    selectedRevision.value = branch
  }
})

onMounted(() => {
  const path = typeof route.query.path === 'string' ? route.query.path : ''
  if (path && route.query.file === 'true') {
    void openFile(path)
  } else {
    void loadDirectory(path)
  }
})
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Repositorio</p>
        <h1 class="text-2xl font-semibold tracking-tight">Archivos</h1>
        <p class="mt-1 text-sm text-muted-foreground">Explora archivos confirmados sin exponer el directorio de trabajo.</p>
      </div>
      <label class="flex items-center gap-2 text-xs text-muted-foreground">
        Revisión
        <select v-model="selectedRevision" class="h-9 rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none focus:ring-2 focus:ring-primary/50">
          <option value="HEAD">HEAD</option>
          <option v-for="branch in overview?.branches ?? []" :key="branch.name" :value="branch.name">{{ branch.name }}</option>
          <option
            v-if="selectedRevision !== 'HEAD' && !overview?.branches.some((branch) => branch.name === selectedRevision)"
            :value="selectedRevision"
          >
            Commit {{ selectedRevision.slice(0, 12) }}
          </option>
        </select>
      </label>
    </div>
    <RouterLink
      v-if="selectedRevision !== 'HEAD' && !overview?.branches.some((branch) => branch.name === selectedRevision)"
      :to="`/commits/${selectedRevision}`"
      class="inline-flex items-center gap-1 text-xs text-primary hover:underline"
    >
      Volver al detalle del commit
    </RouterLink>

    <div v-if="error" class="rounded-md border border-red-500/30 bg-red-500/[0.07] px-4 py-3 text-sm text-red-200" role="alert">{{ error }}</div>
    <Card class="overflow-hidden">
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3">
        <div class="flex min-w-0 items-center gap-1 text-xs">
          <button class="font-mono text-primary hover:underline" @click="loadDirectory('')">raíz</button>
          <template v-for="(crumb, index) in breadcrumbs" :key="`${index}-${crumb}`">
            <ChevronRight class="size-3 shrink-0 text-muted-foreground" />
            <button class="truncate font-mono hover:text-primary hover:underline" @click="goToBreadcrumb(index)">{{ crumb }}</button>
          </template>
        </div>
        <Button v-if="currentPath" variant="ghost" size="sm" @click="loadDirectory(breadcrumbs.slice(0, -1).join('/'))">
          <RotateCcw class="size-3" /> Subir
        </Button>
      </div>

      <div v-if="loading" class="px-5 py-10 text-center text-sm text-muted-foreground">Cargando objetos del repositorio…</div>
      <div v-else-if="!overview?.commits.length" class="px-5 py-14 text-center">
        <Folder class="mx-auto size-8 text-muted-foreground" />
        <p class="mt-3 text-sm font-medium">Aún no hay archivos confirmados</p>
        <p class="mt-1 text-xs text-muted-foreground">El explorador lee objetos confirmados; los cambios locales aparecen en el resumen.</p>
      </div>
      <div v-else-if="!filteredEntries.length && !preview" class="px-5 py-14 text-center text-sm text-muted-foreground">
        {{ searchQuery ? 'No hay archivos que coincidan con la búsqueda.' : 'Este directorio está vacío.' }}
      </div>
      <div v-else-if="!preview" class="divide-y divide-border">
        <button
          v-for="entry in filteredEntries"
          :key="entry.path"
          class="flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-white/[0.03]"
          @click="openEntry(entry)"
        >
          <Folder v-if="entry.kind === 'directory'" class="size-4 shrink-0 text-primary" />
          <File v-else class="size-4 shrink-0 text-muted-foreground" />
          <span class="min-w-0 flex-1 truncate text-sm">{{ entry.name }}</span>
          <Badge v-if="entry.kind === 'directory'" variant="muted">carpeta</Badge>
          <span class="font-mono text-[10px] text-muted-foreground">{{ entry.object_id.slice(0, 8) }}</span>
        </button>
      </div>
      <div v-else>
        <div class="flex items-center justify-between gap-3 border-b border-border px-4 py-3">
          <p class="truncate font-mono text-xs font-semibold">{{ preview.path }}</p>
          <Button variant="outline" size="sm" @click="preview = null">Cerrar vista previa</Button>
        </div>
        <pre class="max-h-[65vh] overflow-auto whitespace-pre-wrap break-words bg-[#0a0d0c] p-5 text-xs leading-5 text-foreground"><code>{{ preview.content }}</code></pre>
      </div>
    </Card>
  </div>
</template>
