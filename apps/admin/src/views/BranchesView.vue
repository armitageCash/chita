<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { GitBranch, GitCommitHorizontal, Trash2, Shield, X } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Card from '@/components/ui/Card.vue'
import { fetchJson, postJson } from '@/lib/api'
import { useDashboardStore } from '@/stores/dashboard'

const { overview, searchQuery, refresh } = useDashboardStore()
const protectedBranches = ref<string[]>([])
const busyBranch = ref<string | null>(null)
const actionError = ref<string | null>(null)
const actionSuccess = ref<string | null>(null)
const pendingDelete = ref<string | null>(null)

async function loadPolicies() {
  try {
    const p = await fetchJson<{ protected_branches: string[] }>('/api/settings/policies')
    protectedBranches.value = p.protected_branches || []
  } catch {
    protectedBranches.value = []
  }
}

onMounted(() => { void loadPolicies() })

const branches = computed(() => {
  const query = searchQuery.value.trim().toLocaleLowerCase()
  return (overview.value?.branches ?? []).filter((branch) => !query || branch.name.toLocaleLowerCase().includes(query))
})

function isProtected(name: string) {
  return protectedBranches.value.includes(name)
}

function askDelete(name: string) {
  actionError.value = null
  actionSuccess.value = null
  pendingDelete.value = name
}

async function confirmDelete() {
  const name = pendingDelete.value
  if (!name) return
  busyBranch.value = name
  actionError.value = null
  actionSuccess.value = null
  try {
    await postJson('/api/branches/delete', { name })
    pendingDelete.value = null
    actionSuccess.value = `Rama "${name}" eliminada.`
    await refresh()
    await loadPolicies()
  } catch (e) {
    actionError.value = e instanceof Error ? e.message : String(e)
  } finally {
    busyBranch.value = null
  }
}
</script>

<template>
  <div class="space-y-6">
    <div>
      <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Repositorio</p>
      <h1 class="text-2xl font-semibold tracking-tight">Ramas</h1>
      <p class="mt-1 text-sm text-muted-foreground">Referencias locales del repositorio Chita actual.</p>
    </div>

    <div v-if="actionError" class="rounded-lg border border-red-500/30 bg-red-500/10 px-4 py-3 text-sm text-red-200">
      {{ actionError }}
    </div>
    <div v-if="actionSuccess" class="rounded-lg border border-primary/30 bg-primary/10 px-4 py-3 text-sm text-primary">
      {{ actionSuccess }}
    </div>

    <Card class="overflow-hidden">
      <div class="flex items-center justify-between border-b border-border px-5 py-4">
        <div>
          <h2 class="text-sm font-semibold">Ramas locales</h2>
          <p class="mt-1 text-xs text-muted-foreground">{{ branches.length }} disponibles</p>
        </div>
        <GitBranch class="size-4 text-primary" />
      </div>
      <div v-if="!branches.length" class="px-5 py-14 text-center">
        <GitBranch class="mx-auto size-7 text-muted-foreground" />
        <p class="mt-3 text-sm font-medium">{{ searchQuery ? 'No hay coincidencias' : 'No hay ramas todavía' }}</p>
        <p class="mt-1 text-xs text-muted-foreground">
          {{ searchQuery ? 'Prueba otro nombre de rama.' : 'La rama inicial aparecerá después del primer commit.' }}
        </p>
      </div>
      <div v-else class="divide-y divide-border">
        <div v-for="branch in branches" :key="branch.name" class="flex flex-wrap items-center gap-3 px-5 py-4">
          <div class="grid size-8 shrink-0 place-items-center rounded-md border border-border bg-muted text-primary">
            <GitBranch class="size-4" />
          </div>
          <div class="min-w-0 flex-1">
            <p class="truncate font-mono text-sm font-medium">{{ branch.name }}</p>
            <p class="mt-1 flex items-center gap-1.5 text-[11px] text-muted-foreground">
              <GitCommitHorizontal class="size-3" />
              {{ branch.target_commit.slice(0, 12) }}
            </p>
          </div>
          <Badge v-if="branch.is_current" variant="success">Actual</Badge>
          <Badge v-if="isProtected(branch.name)" variant="warning" class="gap-1"><Shield class="size-3" /> Protegida</Badge>
          <Badge v-if="!branch.is_current && !isProtected(branch.name)" variant="outline">Local</Badge>
          <button
            v-if="!branch.is_current && !isProtected(branch.name)"
            class="inline-flex items-center gap-1.5 rounded-md border border-red-500/30 bg-red-500/10 px-2.5 py-1.5 text-[11px] font-medium text-red-200 hover:bg-red-500/20 disabled:opacity-50"
            :disabled="busyBranch === branch.name"
            @click="askDelete(branch.name)"
            title="Eliminar rama"
          >
            <Trash2 class="size-3.5" />
            Eliminar
          </button>
        </div>
      </div>
    </Card>

    <div v-if="pendingDelete" class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" @click.self="pendingDelete = null">
      <div class="w-full max-w-md rounded-xl border border-border bg-[#111615] p-5 shadow-2xl">
        <div class="flex items-start justify-between gap-3">
          <div>
            <h3 class="text-base font-semibold text-foreground">Eliminar rama</h3>
            <p class="mt-1 text-sm text-muted-foreground">Esta acción elimina la referencia local de la rama. No borra commits.</p>
          </div>
          <button class="rounded-md border border-border bg-muted p-1.5 text-muted-foreground hover:bg-accent hover:text-foreground" @click="pendingDelete = null" aria-label="Cerrar">
            <X class="size-4" />
          </button>
        </div>

        <div class="mt-4 rounded-md border border-border bg-card/50 px-3 py-2">
          <p class="text-[11px] text-muted-foreground">Rama</p>
          <p class="mt-1 font-mono text-sm text-foreground">{{ pendingDelete }}</p>
        </div>

        <p v-if="actionError" class="mt-3 rounded-md border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-200">{{ actionError }}</p>

        <div class="mt-5 flex items-center justify-end gap-2">
          <button class="rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent" @click="pendingDelete = null">Cancelar</button>
          <button
            class="inline-flex items-center gap-2 rounded-md border border-red-500/30 bg-red-500/10 px-3 py-2 text-sm font-medium text-red-200 hover:bg-red-500/20 disabled:opacity-50"
            :disabled="busyBranch === pendingDelete"
            @click="confirmDelete"
          >
            <Trash2 class="size-4" />
            {{ busyBranch === pendingDelete ? 'Eliminando…' : 'Eliminar rama' }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
