<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { RefreshCw, FileBox, Package, Loader2 } from '@lucide/vue'
import Card from '@/components/ui/Card.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import { fetchJson } from '@/lib/api'
import { toast } from '@/lib/toast'

type ArtifactItem = { name: string; path: string; size?: number | null; created_at?: string | null; run_id?: string | null; workflow?: string | null }

const loading = ref(true)
const error = ref<string | null>(null)
const items = ref<ArtifactItem[]>([])

async function load() {
  loading.value = true
  error.value = null
  try { items.value = await fetchJson<ArtifactItem[]>('/api/artifacts') }
  catch (e) {
    const msg = e instanceof Error ? e.message : String(e)
    error.value = msg
    toast.error('No se pudieron cargar los artefactos', msg)
    items.value = []
  }
  finally { loading.value = false }
}

function fmtSize(n?: number | null) {
  if (n == null) return '-'
  if (n < 1024) return `${n} B`
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`
  return `${(n / 1024 / 1024).toFixed(1)} MB`
}

function fmtDate(v?: string | null) {
  if (!v) return ''
  const d = new Date(v)
  return Number.isNaN(d.getTime()) ? v : d.toLocaleString()
}

onMounted(load)
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <p class="text-sm text-muted-foreground">Línea de tiempo de empaquetado y distribución (artefactos locales del repo).</p>
      <button class="inline-flex items-center gap-2 rounded-md border border-border bg-muted px-3 py-2 text-sm text-foreground hover:bg-accent disabled:opacity-50" :disabled="loading" @click="load">
        <Loader2 v-if="loading" class="size-4 animate-spin" />
        <RefreshCw v-else class="size-4" />
        {{ loading ? 'Actualizando…' : 'Actualizar' }}
      </button>
    </div>

    <div v-if="error" class="rounded-lg border border-amber-500/30 bg-amber-500/10 px-4 py-3 text-sm text-amber-100">{{ error }}</div>

    <Card class="overflow-hidden">
      <div class="flex items-center justify-between gap-3 border-b border-border px-5 py-4">
        <div>
          <h2 class="text-sm font-semibold">Línea de tiempo de artefactos</h2>
          <p class="mt-1 text-xs text-muted-foreground">Historial de paquetes/artefactos generados por Actions.</p>
        </div>
        <div class="text-xs text-muted-foreground">{{ items.length }} total</div>
      </div>

      <div v-if="loading" class="px-5 py-5">
        <div class="space-y-6">
          <div v-for="n in 3" :key="n" class="grid grid-cols-[28px_minmax(0,1fr)] gap-4">
            <div class="flex flex-col items-center">
              <Skeleton class="size-7 rounded-full" />
              <div class="mt-2 h-full w-px bg-border/60"></div>
            </div>
            <div class="space-y-2 pb-2">
              <Skeleton class="h-4 w-2/3" />
              <Skeleton class="h-3 w-1/3" />
              <Skeleton class="h-14 w-full" />
            </div>
          </div>
        </div>
      </div>

      <div v-else-if="!items.length" class="px-5 py-12 text-center">
        <div class="mx-auto grid size-10 place-items-center rounded-full border border-border bg-muted/40">
          <Package class="size-4 text-muted-foreground" />
        </div>
        <p class="mt-3 text-sm font-medium text-foreground">No hay artefactos todavía</p>
        <p class="mt-1 text-xs text-muted-foreground">Cuando una Action publique artefactos en <span class="font-mono text-foreground/80">.chita/artifacts/</span>, aparecerán aquí.</p>
      </div>

      <div v-else class="px-5 py-5">
        <div class="relative">
          <div class="absolute bottom-2 left-[13px] top-2 w-px bg-border"></div>
          <div class="space-y-5">
            <article v-for="(a, idx) in items" :key="a.path" class="relative grid grid-cols-[28px_minmax(0,1fr)] gap-4">
              <div class="relative z-10 flex justify-center">
                <div class="grid size-7 place-items-center rounded-full border border-primary/40 bg-primary/15 text-primary shadow-sm">
                  <FileBox class="size-3.5" />
                </div>
              </div>

              <div class="min-w-0 rounded-lg border border-border bg-card/60 p-4">
                <div class="flex flex-wrap items-start justify-between gap-3">
                  <div class="min-w-0">
                    <div class="flex flex-wrap items-center gap-2">
                      <h3 class="truncate text-sm font-semibold text-foreground">{{ a.name }}</h3>
                      <span class="rounded border border-primary/30 bg-primary/10 px-1.5 py-0.5 text-[10px] text-primary">Empaquetado</span>
                      <span v-if="idx === 0" class="rounded border border-sky-500/30 bg-sky-500/10 px-1.5 py-0.5 text-[10px] text-sky-200">Más reciente</span>
                    </div>
                    <div class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
                      <span class="font-mono text-foreground/80">{{ fmtSize(a.size) }}</span>
                      <span v-if="a.workflow">{{ a.workflow }}</span>
                      <span v-if="a.run_id" class="font-mono">run {{ a.run_id.slice(0, 8) }}</span>
                      <span v-if="a.created_at">{{ fmtDate(a.created_at) }}</span>
                    </div>
                  </div>
                </div>

                <div class="mt-3 rounded-md border border-border/70 bg-[#0f1413] px-3 py-2 text-[11px] text-muted-foreground">
                  <span class="block text-[10px] uppercase tracking-[0.08em] text-muted-foreground/80">Ruta</span>
                  <span class="mt-1 block truncate font-mono text-foreground/80">{{ a.path }}</span>
                </div>
              </div>
            </article>
          </div>
        </div>
      </div>
    </Card>
  </div>
</template>
