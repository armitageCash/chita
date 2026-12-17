<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { Tag, Plus, GitCommitHorizontal } from '@lucide/vue'
import Card from '@/components/ui/Card.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import { fetchJson, postJson } from '@/lib/api'

type TagItem = { name: string; target?: string | null; message?: string | null; created_at?: string | null }

const loading = ref(true)
const error = ref<string | null>(null)
const tags = ref<TagItem[]>([])
const name = ref('')
const target = ref('HEAD')
const message = ref('')
const busy = ref(false)

async function load() {
  loading.value = true
  error.value = null
  try {
    tags.value = await fetchJson<TagItem[]>('/api/tags')
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
    tags.value = []
  } finally {
    loading.value = false
  }
}

async function createTag() {
  if (!name.value.trim() || busy.value) return
  busy.value = true
  error.value = null
  try {
    await postJson('/api/tags', { name: name.value.trim(), target: target.value.trim() || 'HEAD', message: message.value.trim() || null })
    name.value = ''; message.value = ''; target.value = 'HEAD'
    await load()
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}

onMounted(load)
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <div>
        <p class="text-sm text-muted-foreground">Marca versiones importantes del repositorio.</p>
      </div>
      <div class="text-xs text-muted-foreground">{{ tags.length }} tag(s)</div>
    </div>

    <div v-if="error" class="rounded-lg border border-amber-500/30 bg-amber-500/10 px-4 py-3 text-sm text-amber-100">{{ error }}</div>

    <div class="grid gap-6 xl:grid-cols-[420px_minmax(0,1fr)]">
      <Card class="p-5 space-y-4">
        <div>
          <h2 class="text-sm font-semibold">Crear tag</h2>
          <p class="mt-1 text-xs text-muted-foreground">Crea un tag local (estilo Git) apuntando a un commit.</p>
        </div>
        <label class="block text-[11px] font-medium text-muted-foreground">
          <span class="mb-1.5 block">Nombre</span>
          <input v-model="name" type="text" placeholder="v0.1.0" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none focus:ring-2 focus:ring-primary/30" />
        </label>
        <label class="block text-[11px] font-medium text-muted-foreground">
          <span class="mb-1.5 block">Target (commit o ref)</span>
          <input v-model="target" type="text" placeholder="HEAD" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none focus:ring-2 focus:ring-primary/30" />
        </label>
        <label class="block text-[11px] font-medium text-muted-foreground">
          <span class="mb-1.5 block">Mensaje (opcional)</span>
          <input v-model="message" type="text" placeholder="Release inicial" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none focus:ring-2 focus:ring-primary/30" />
        </label>
        <div class="flex justify-end">
          <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy || !name.trim()" @click="createTag">
            <Plus class="size-4" /> Crear tag
          </button>
        </div>
      </Card>

      <Card class="overflow-hidden">
        <div class="border-b border-border px-5 py-4">
          <h2 class="text-sm font-semibold">Tags</h2>
        </div>
        <div v-if="loading" class="p-5 space-y-3"><Skeleton class="h-10 w-full" /><Skeleton class="h-10 w-full" /></div>
        <div v-else-if="!tags.length" class="px-5 py-10 text-sm text-muted-foreground">
          No hay tags todavía. Crea el primero (ej. <span class="font-mono text-foreground/80">v0.1.0</span>).
        </div>
        <div v-else class="divide-y divide-border">
          <div v-for="t in tags" :key="t.name" class="flex items-center justify-between gap-4 px-5 py-4">
            <div class="min-w-0">
              <div class="flex items-center gap-2">
                <Tag class="size-4 text-primary" />
                <span class="font-mono text-sm text-foreground">{{ t.name }}</span>
              </div>
              <p v-if="t.message" class="mt-1 text-xs text-muted-foreground">{{ t.message }}</p>
            </div>
            <div class="shrink-0 text-right text-xs text-muted-foreground">
              <div class="inline-flex items-center gap-1.5 font-mono"><GitCommitHorizontal class="size-3.5" />{{ (t.target || '').slice(0,12) || '-' }}</div>
              <p v-if="t.created_at" class="mt-1">{{ new Date(t.created_at).toLocaleString() }}</p>
            </div>
          </div>
        </div>
      </Card>
    </div>
  </div>
</template>
