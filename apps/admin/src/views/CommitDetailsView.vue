<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { RouterLink, useRoute } from 'vue-router'
import { ArrowLeft, FileCode2, FolderTree, GitCommitHorizontal } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import { fetchJson, type CommitDetails } from '@/lib/api'

const route = useRoute()
const details = ref<CommitDetails | null>(null)
const loading = ref(false)
const error = ref<string | null>(null)
const revision = computed(() => typeof route.params.id === 'string' ? route.params.id : '')
let requestSequence = 0

watch(revision, () => {
  void loadCommit()
}, { immediate: true })

async function loadCommit() {
  if (!revision.value) return
  const sequence = ++requestSequence
  loading.value = true
  error.value = null
  try {
    const result = await fetchJson<CommitDetails>(`/api/commits/${encodeURIComponent(revision.value)}`)
    if (sequence === requestSequence) details.value = result
  } catch (cause) {
    if (sequence === requestSequence) {
      error.value = cause instanceof Error ? cause.message : 'No se pudo cargar el detalle del commit'
      details.value = null
    }
  } finally {
    if (sequence === requestSequence) loading.value = false
  }
}

function formatDate(value: string) {
  return new Date(value).toLocaleString('es-ES', { dateStyle: 'medium', timeStyle: 'short' })
}

function statusLabel(status: string) {
  return ({
    added: 'Añadido',
    deleted: 'Eliminado',
    modified: 'Modificado',
    mode_changed: 'Permisos cambiados',
  } as Record<string, string>)[status] ?? status
}

function lineClass(line: string) {
  if (line.startsWith('+++') || line.startsWith('---') || line.startsWith('@@')) {
    return 'text-sky-300 bg-sky-400/[0.06]'
  }
  if (line.startsWith('+')) return 'text-emerald-200 bg-emerald-500/[0.09]'
  if (line.startsWith('-')) return 'text-red-200 bg-red-500/[0.09]'
  return 'text-muted-foreground'
}
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-end justify-between gap-4">
      <div>
        <RouterLink to="/commits" class="mb-3 inline-flex items-center gap-1 text-xs text-muted-foreground hover:text-primary">
          <ArrowLeft class="size-3.5" /> Volver al historial
        </RouterLink>
        <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Repositorio</p>
        <h1 class="text-2xl font-semibold tracking-tight">Detalle del commit</h1>
      </div>
      <RouterLink
        v-if="details"
        :to="{ path: '/code', query: { revision: details.commit.id } }"
        class="inline-flex h-9 items-center gap-2 rounded-md border border-border bg-card px-3 text-xs font-medium hover:border-primary/50 hover:text-primary"
      >
        <FolderTree class="size-3.5" /> Explorar árbol de este commit
      </RouterLink>
    </div>

    <div v-if="error" class="rounded-md border border-red-500/30 bg-red-500/[0.07] px-4 py-3 text-sm text-red-200" role="alert">
      {{ error }}
      <Button variant="outline" size="sm" class="ml-3" @click="loadCommit">Reintentar</Button>
    </div>

    <Card v-if="loading && !details" class="p-8 text-sm text-muted-foreground">Cargando commit…</Card>
    <template v-else-if="details">
      <Card class="space-y-4 p-5">
        <div class="flex flex-wrap items-start justify-between gap-4">
          <div class="min-w-0">
            <h2 class="break-words text-lg font-semibold">{{ details.commit.message }}</h2>
            <p class="mt-2 text-xs text-muted-foreground">
              {{ details.commit.author }} · {{ formatDate(details.commit.timestamp) }}
            </p>
          </div>
          <Badge variant="outline" class="font-mono">{{ details.commit.short_id }}</Badge>
        </div>
        <div class="flex flex-wrap gap-2 text-xs">
          <Badge variant="success">+{{ details.insertions }} líneas</Badge>
          <Badge variant="warning">−{{ details.deletions }} líneas</Badge>
          <Badge variant="muted">{{ details.files.length }} archivos</Badge>
          <Badge v-if="details.parent_id" variant="outline" class="font-mono">
            padre {{ details.parent_id.slice(0, 12) }}
          </Badge>
          <Badge v-else variant="outline">commit inicial</Badge>
        </div>
      </Card>

      <div v-if="details.truncated" class="rounded-md border border-amber-500/30 bg-amber-500/[0.07] px-4 py-3 text-xs text-amber-100" role="status">
        El diff está limitado para proteger memoria; abre los archivos para inspeccionar el contenido completo del commit.
      </div>

      <Card v-if="!details.files.length" class="px-5 py-14 text-center">
        <GitCommitHorizontal class="mx-auto size-8 text-muted-foreground" />
        <p class="mt-3 text-sm font-medium">No hay cambios de archivo</p>
      </Card>

      <Card v-for="file in details.files" :key="file.path" class="overflow-hidden">
        <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border px-4 py-3">
          <div class="flex min-w-0 items-center gap-2">
            <FileCode2 class="size-4 shrink-0 text-muted-foreground" />
            <span class="truncate font-mono text-xs font-medium">{{ file.path }}</span>
            <Badge variant="muted">{{ statusLabel(file.status) }}</Badge>
          </div>
          <div class="flex items-center gap-3">
            <span class="font-mono text-xs text-emerald-300">+{{ file.additions }}</span>
            <span class="font-mono text-xs text-red-300">−{{ file.deletions }}</span>
            <RouterLink
              :to="{
                path: '/code',
                query: {
                  revision: file.status === 'deleted' && details.parent_id ? details.parent_id : details.commit.id,
                  path: file.path,
                  file: 'true',
                },
              }"
              class="text-xs text-primary hover:underline"
            >
              Ver archivo
            </RouterLink>
          </div>
        </div>
        <div v-if="file.binary" class="px-4 py-5 text-xs text-muted-foreground">Archivo binario: no hay diff de texto.</div>
        <div v-else-if="file.truncated" class="px-4 py-5 text-xs text-muted-foreground">Diff demasiado grande; explora el archivo para inspeccionarlo.</div>
        <div v-else-if="file.diff" class="max-h-[520px] overflow-auto py-2">
          <div
            v-for="(line, index) in file.diff.split(/\r?\n/)"
            :key="`${index}-${line}`"
            class="grid grid-cols-[minmax(0,1fr)] px-4 py-0.5 font-mono text-[11px] leading-5"
            :class="lineClass(line)"
          >
            <code class="whitespace-pre-wrap break-all">{{ line || ' ' }}</code>
          </div>
        </div>
        <div v-else class="px-4 py-5 text-xs text-muted-foreground">El modo del archivo cambió; el contenido no tiene diferencias de texto.</div>
      </Card>
    </template>
  </div>
</template>
