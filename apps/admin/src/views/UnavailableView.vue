<script setup lang="ts">
import { CircleDashed, GitPullRequest, Package, Workflow } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Card from '@/components/ui/Card.vue'

defineProps<{
  title: string
  description: string
}>()

const icons = {
  'Pull requests': GitPullRequest,
  Pipelines: Workflow,
  Artefactos: Package,
}
</script>

<template>
  <div class="space-y-6">
    <div>
      <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Forge</p>
      <h1 class="text-2xl font-semibold tracking-tight">{{ title }}</h1>
      <p class="mt-1 text-sm text-muted-foreground">Esta capacidad forma parte de la hoja de ruta de Chita Admin.</p>
    </div>
    <Card class="flex min-h-[360px] flex-col items-center justify-center px-6 py-12 text-center">
      <div class="grid size-14 place-items-center rounded-2xl border border-primary/20 bg-primary/10 text-primary">
        <component :is="icons[title as keyof typeof icons] ?? CircleDashed" class="size-7" />
      </div>
      <Badge variant="warning" class="mt-5">Backend no disponible</Badge>
      <h2 class="mt-4 text-lg font-semibold">{{ title }} aún no está disponible</h2>
      <p class="mt-2 max-w-lg text-sm leading-6 text-muted-foreground">{{ description }}</p>
      <p class="mt-4 text-xs text-muted-foreground">No se muestran registros ni acciones ficticias; esta vista se activará cuando exista el servicio real.</p>
    </Card>
  </div>
</template>
