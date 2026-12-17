<script setup lang="ts">
import { computed } from 'vue'
import { RouterLink } from 'vue-router'
import { ArrowUpRight, GitCommitHorizontal } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Card from '@/components/ui/Card.vue'
import { useDashboardStore } from '@/stores/dashboard'

const { overview, loading, searchQuery } = useDashboardStore()
const commits = computed(() => {
  const query = searchQuery.value.trim().toLocaleLowerCase()
  return (overview.value?.commits ?? []).filter((commit) => !query
    || commit.message.toLocaleLowerCase().includes(query)
    || commit.author.toLocaleLowerCase().includes(query)
    || commit.short_id.toLocaleLowerCase().includes(query))
})

function formatDate(value: string) {
  return new Date(value).toLocaleString('es-ES', { dateStyle: 'medium', timeStyle: 'short' })
}
</script>

<template>
  <div class="space-y-6">
    <div>
      <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Repositorio</p>
      <h1 class="text-2xl font-semibold tracking-tight">Commits</h1>
      <p class="mt-1 text-sm text-muted-foreground">Historial reciente de la rama actual.</p>
    </div>
    <Card class="overflow-hidden">
      <div class="flex items-center justify-between border-b border-border px-5 py-4">
        <div>
          <h2 class="text-sm font-semibold">Historial de commits</h2>
          <p class="mt-1 text-xs text-muted-foreground">Se muestran hasta 20 commits recientes.</p>
        </div>
        <Badge variant="outline">{{ commits.length }} resultados</Badge>
      </div>
      <div v-if="loading && !overview" class="p-8 text-sm text-muted-foreground">Cargando historial…</div>
      <div v-else-if="!commits.length" class="px-5 py-16 text-center">
        <GitCommitHorizontal class="mx-auto size-8 text-muted-foreground" />
        <p class="mt-3 text-sm font-medium">{{ searchQuery ? 'No hay coincidencias' : 'Aún no hay commits' }}</p>
        <p class="mt-1 text-xs text-muted-foreground">
          {{ searchQuery ? 'Prueba otro término de búsqueda.' : 'El historial aparecerá cuando crees el primer commit.' }}
        </p>
      </div>
      <div v-else class="divide-y divide-border">
        <RouterLink
          v-for="commit in commits"
          :key="commit.id"
          :to="`/commits/${commit.id}`"
          class="flex gap-4 px-5 py-4 transition-colors hover:bg-white/[0.02]"
          :aria-label="`Ver diff y archivos de ${commit.message}`"
        >
          <div class="mt-0.5 grid size-8 shrink-0 place-items-center rounded-full border border-border bg-muted text-primary">
            <GitCommitHorizontal class="size-4" />
          </div>
          <div class="min-w-0 flex-1">
            <h2 class="break-words text-sm font-semibold">{{ commit.message }}</h2>
            <p class="mt-1 text-xs text-muted-foreground">{{ commit.author }} · {{ formatDate(commit.timestamp) }}</p>
          </div>
          <Badge variant="outline" class="h-fit shrink-0 font-mono">{{ commit.short_id }}</Badge>
          <ArrowUpRight class="mt-1 size-4 shrink-0 text-muted-foreground" />
        </RouterLink>
      </div>
    </Card>
  </div>
</template>
