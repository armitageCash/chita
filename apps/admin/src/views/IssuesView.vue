<script setup lang="ts">
import { computed, ref } from 'vue'
import { RouterLink } from 'vue-router'
import { CircleDot, Plus } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Card from '@/components/ui/Card.vue'
import MarkdownEditor from '@/components/ui/MarkdownEditor.vue'
import Avatar from '@/components/ui/Avatar.vue'
import TagInput from '@/components/ui/TagInput.vue'
import { postJson, type IssueSummary } from '@/lib/api'
import { useDashboardStore } from '@/stores/dashboard'

const { issues, searchQuery, refresh } = useDashboardStore()

const openForm = ref(false)
const busy = ref(false)
const formError = ref<string | null>(null)
const title = ref('')
const body = ref('')
const labels = ref<string[]>([])
const statusFilter = ref<'all' | 'open' | 'closed'>('all')

const filtered = computed(() => {
  const query = searchQuery.value.trim().toLocaleLowerCase()
  return issues.value.filter((issue) => {
    if (statusFilter.value !== 'all' && issue.status !== statusFilter.value) return false
    return (
      !query ||
      issue.title.toLocaleLowerCase().includes(query) ||
      issue.body.toLocaleLowerCase().includes(query) ||
      (issue.assignee ?? '').toLocaleLowerCase().includes(query) ||
      issue.labels.some((l) => l.toLocaleLowerCase().includes(query))
    )
  })
})

function statusLabel(status: string) {
  return status === 'closed' ? 'Cerrado' : 'Abierto'
}

function statusVariant(status: string): 'success' | 'muted' {
  return status === 'closed' ? 'muted' : 'success'
}

function formatDate(value: string) {
  const date = new Date(value)
  return Number.isNaN(date.getTime()) ? value : date.toLocaleString()
}

function resetForm() {
  title.value = ''
  body.value = ''
  labels.value = []
  formError.value = null
}

async function createIssue() {
  formError.value = null
  const t = title.value.trim()
  if (!t) { formError.value = 'El titulo es obligatorio.'; return }
  busy.value = true
  try {
    await postJson<IssueSummary>('/api/issues', { title: t, body: body.value.trim(), labels: labels.value })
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
        <h1 class="text-2xl font-semibold tracking-tight">Issues</h1>
        <p class="mt-1 text-sm text-muted-foreground">Reporta, discute y da seguimiento a trabajo del repositorio.</p>
      </div>
      <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20" @click="openForm = !openForm; if (openForm) resetForm()">
        <Plus class="size-4" /> Nuevo issue
      </button>
    </div>

    <Card v-if="openForm" class="p-5">
      <h2 class="text-sm font-semibold">Nuevo issue</h2>
      <div class="mt-4 grid gap-4">
        <label class="block text-xs font-medium text-muted-foreground">
          <span class="mb-1.5 block">Titulo</span>
          <input v-model="title" type="text" class="w-full rounded-lg border border-border bg-[#0f1413] px-3 py-2.5 text-sm text-foreground outline-none ring-primary/30 focus:ring-2" placeholder="Describe el problema o tarea" />
        </label>
        <label class="block text-xs font-medium text-muted-foreground">
          <span class="mb-1.5 block">Descripcion</span>
          <MarkdownEditor v-model="body" :rows="6" placeholder="Describe el contexto en Markdown…" />
        </label>
        <div class="block text-xs font-medium text-muted-foreground">
          <span class="mb-1.5 block">Labels</span>
          <TagInput v-model="labels" placeholder="Escribe un label y presiona Enter o coma…" />
          <p class="mt-1.5 text-[11px] text-muted-foreground/70">Tip: coma o Enter para agregar.</p>
        </div>
      </div>
      <p v-if="formError" class="mt-3 rounded-md border border-red-500/30 bg-red-500/[0.07] px-3 py-2 text-xs text-red-200">{{ formError }}</p>
      <div class="mt-4 flex items-center gap-3">
        <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:cursor-not-allowed disabled:opacity-50" :disabled="busy" @click="createIssue">Crear issue</button>
        <button class="rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent" @click="openForm = false">Cancelar</button>
      </div>
    </Card>

    <Card class="overflow-hidden">
      <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border px-5 py-4">
        <div>
          <h2 class="text-sm font-semibold">Issues</h2>
          <p class="mt-1 text-xs text-muted-foreground">{{ filtered.length }} visibles</p>
        </div>
        <div class="flex items-center gap-2">
          <div class="flex rounded-lg border border-border bg-[#0f1413] p-1 text-xs">
            <button v-for="opt in [{v:'all',l:'Todos'},{v:'open',l:'Abiertos'},{v:'closed',l:'Cerrados'}]" :key="opt.v" class="rounded-md px-2.5 py-1.5 transition" :class="statusFilter === opt.v ? 'bg-primary/15 text-primary' : 'text-muted-foreground hover:text-foreground'" @click="statusFilter = opt.v as any">{{ opt.l }}</button>
          </div>
          <CircleDot class="size-4 text-primary" />
        </div>
      </div>

      <div v-if="!filtered.length" class="px-5 py-14 text-center">
        <CircleDot class="mx-auto size-7 text-muted-foreground" />
        <p class="mt-3 text-sm font-medium">{{ searchQuery || statusFilter !== 'all' ? 'No hay coincidencias' : 'No hay issues todavia' }}</p>
        <p class="mt-1 text-xs text-muted-foreground">{{ searchQuery || statusFilter !== 'all' ? 'Prueba otro filtro o busqueda.' : 'Usa "Nuevo issue" para crear el primero.' }}</p>
      </div>

      <div v-else class="divide-y divide-border">
        <RouterLink v-for="issue in filtered" :key="issue.id" :to="`/issues/${issue.id}`" class="flex flex-wrap items-center gap-3 px-5 py-4 hover:bg-muted/30">
          <div class="grid size-8 shrink-0 place-items-center rounded-md border border-border bg-muted text-primary">
            <CircleDot class="size-4" />
          </div>
          <div class="min-w-0 flex-1">
            <p class="truncate font-medium text-foreground">{{ issue.title }}</p>
            <p class="mt-1 flex flex-wrap items-center gap-1.5 text-[11px] text-muted-foreground">
              <span>#{{ issue.id.slice(0, 8) }}</span>
              <span>·</span>
              <span>{{ issue.author }}</span>
              <span v-if="issue.assignee" class="inline-flex items-center gap-1.5">· <Avatar :name="issue.assignee" size="sm" /> asignado a <span class="text-foreground/80">{{ issue.assignee }}</span></span>
              <span v-if="issue.labels.length">·</span>
              <span v-for="label in issue.labels" :key="label" class="rounded bg-muted px-1.5 py-0.5 text-foreground/80">{{ label }}</span>
            </p>
          </div>
          <div class="flex items-center gap-2">
            <Badge :variant="statusVariant(issue.status)">{{ statusLabel(issue.status) }}</Badge>
            <span class="text-[11px] text-muted-foreground">{{ formatDate(issue.updated_at) }}</span>
          </div>
        </RouterLink>
      </div>
    </Card>
  </div>
</template>
