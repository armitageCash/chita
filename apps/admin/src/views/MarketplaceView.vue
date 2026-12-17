<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Store, Shield, Download, Trash2, Play, Loader2, AlertTriangle, Bug, FileCode2, XCircle, GitPullRequest, Wand2, Package } from '@lucide/vue'
import Card from '@/components/ui/Card.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import Badge from '@/components/ui/Badge.vue'
import Button from '@/components/ui/Button.vue'
import { fetchJson, postJson } from '@/lib/api'
import { toast } from '@/lib/toast'
import { useDashboardStore } from '@/stores/dashboard'

type Pricing = { kind: 'free'|'one_time'|'subscription'|string; label: string; price?: string | null }
type Addon = { id: string; name: string; tagline: string; description: string; category: string; publisher: string; pricing: Pricing; capabilities: string[]; featured: boolean }
type Installed = { installed: string[] }
type Finding = { id: string; severity: 'critical'|'warning'|'info'|string; kind: string; title: string; summary: string; file: string; line?: number | null; suggestion: string; status: string }
type ReviewRun = { id: string; addon_id: string; target: string; created_at: string; summary: string; findings: Finding[] }
type RukitoConfig = { provider: string; base_url: string; model: string; has_api_key: boolean; api_key_masked?: string | null; enabled: boolean }

const { overview, refresh } = useDashboardStore()
const loading = ref(true)
const catalog = ref<Addon[]>([])
const installed = ref<string[]>([])
const selectedId = ref('rukito-review')
const busyInstall = ref<string | null>(null)
const runningReview = ref(false)
const review = ref<ReviewRun | null>(null)
const actionBusy = ref<string | null>(null)
const configOpen = ref(false)
const configSaving = ref(false)
const config = ref<RukitoConfig>({ provider: 'openai_compatible', base_url: 'https://api.openai.com/v1', model: 'gpt-4o-mini', has_api_key: false, api_key_masked: null, enabled: false })
const apiKeyInput = ref('')

const selected = computed(() => catalog.value.find(a => a.id === selectedId.value) || null)
const installedSet = computed(() => new Set(installed.value))

async function loadConfig() {
  try {
    config.value = await fetchJson<RukitoConfig>('/api/marketplace/rukito/config')
  } catch { /* optional */ }
}

async function load() {
  loading.value = true
  try {
    const [cat, inst] = await Promise.all([
      fetchJson<Addon[]>('/api/marketplace/catalog'),
      fetchJson<Installed>('/api/marketplace/installed'),
    ])
    catalog.value = cat
    installed.value = inst.installed || []
    if (!selectedId.value && cat.length) selectedId.value = cat[0].id
    await loadConfig()
  } catch (e) {
    toast.error('No se pudo cargar el marketplace', e instanceof Error ? e.message : String(e))
  } finally {
    loading.value = false
  }
}

async function saveConfig() {
  configSaving.value = true
  try {
    const body: any = {
      provider: config.value.provider,
      base_url: config.value.base_url,
      model: config.value.model,
      enabled: config.value.enabled,
      api_key: apiKeyInput.value.trim() ? apiKeyInput.value.trim() : '***KEEP***',
    }
    config.value = await postJson<RukitoConfig>('/api/marketplace/rukito/config', body)
    apiKeyInput.value = ''
    toast.success('Configuración guardada', 'La configuración de Rukito Review se guardó localmente.')
    configOpen.value = false
  } catch (e) {
    toast.error('No se pudo guardar la configuración', e instanceof Error ? e.message : String(e))
  } finally {
    configSaving.value = false
  }
}

async function installAddon(id: string) {
  busyInstall.value = id
  try {
    const r = await postJson<Installed>('/api/marketplace/install', { id })
    installed.value = r.installed || []
    toast.success('Addon instalado', `${id} ya está disponible en este repositorio.`)
  } catch (e) { toast.error('No se pudo instalar el addon', e instanceof Error ? e.message : String(e)) }
  finally { busyInstall.value = null }
}

async function uninstallAddon(id: string) {
  busyInstall.value = id
  try {
    const r = await postJson<Installed>('/api/marketplace/uninstall', { id })
    installed.value = r.installed || []
    toast.success('Addon desinstalado', `${id} fue removido.`)
  } catch (e) { toast.error('No se pudo desinstalar el addon', e instanceof Error ? e.message : String(e)) }
  finally { busyInstall.value = null }
}

function priceBadge(p: Pricing) {
  if (p.kind === 'free') return { label: p.label || 'Gratis', variant: 'success' as const }
  if (p.kind === 'one_time') return { label: p.price ? `${p.label} · ${p.price}` : p.label, variant: 'outline' as const }
  return { label: p.price ? `${p.label} · ${p.price}` : p.label, variant: 'warning' as const }
}

function severityVariant(s: string): 'danger' | 'warning' | 'muted' {
  if (s === 'critical') return 'danger'
  if (s === 'warning') return 'warning'
  return 'muted'
}
function severityIcon(s: string) {
  if (s === 'critical') return Shield
  if (s === 'warning') return AlertTriangle
  return Bug
}

async function runReview() {
  if (!selected.value) return
  runningReview.value = true
  try {
    review.value = await postJson<ReviewRun>('/api/marketplace/review', { target: 'working_tree' })
    toast.success('Review completado', `${review.value.findings.length} hallazgos encontrados.`)
  } catch (e) { toast.error('No se pudo ejecutar el review', e instanceof Error ? e.message : String(e)) }
  finally { runningReview.value = false }
}

function markFinding(id: string, status: 'rejected' | 'applied') {
  if (!review.value) return
  const f = review.value.findings.find(x => x.id === id)
  if (f) f.status = status
}

async function rejectFinding(f: Finding) {
  markFinding(f.id, 'rejected')
  toast.info('Hallazgo rechazado', f.title)
}

async function applyFinding(f: Finding) {
  actionBusy.value = f.id
  try {
    // MVP: no auto-patch engine yet for all cases; mark as applied after user confirmation flow.
    markFinding(f.id, 'applied')
    toast.success('Sugerencia marcada como aplicada', 'MVP: aplica el cambio en código y vuelve a ejecutar el review para validar.')
  } finally { actionBusy.value = null }
}

async function createDraftPr(f: Finding) {
  actionBusy.value = f.id
  try {
    const source = overview.value?.current_branch || 'main'
    const branches = (overview.value?.branches ?? []).map(b => b.name)
    const target = branches.find(b => b !== source) || ''
    if (!target) {
      toast.error('No se pudo crear el draft PR', 'Necesitas al menos otra rama destino para crear un PR.')
      return
    }
    const title = `[Draft] Fix: ${f.title}`
    const description = `## Hallazgo de Rukito Review\n\n- Severidad: ${f.severity}\n- Tipo: ${f.kind}\n- Archivo: ${f.file}${f.line ? `:${f.line}` : ''}\n\n### Resumen\n${f.summary}\n\n### Sugerencia\n${f.suggestion}\n`
    await postJson('/api/pull-requests', { title, source_branch: source, target_branch: target, description, assignee: null })
    if (review.value) {
      const item = review.value.findings.find(x => x.id === f.id)
      if (item) item.status = 'draft_pr'
    }
    await refresh()
    toast.success('Draft PR creado', title)
  } catch (e) {
    toast.error('No se pudo crear el draft PR', e instanceof Error ? e.message : String(e))
  } finally { actionBusy.value = null }
}

onMounted(load)
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-end justify-between gap-4">
      <div>
        <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Extensiones</p>
        <h1 class="text-2xl font-semibold tracking-tight">Marketplace</h1>
        <p class="mt-1 text-sm text-muted-foreground">Instala addons/plugins para ampliar Chita. Modelo local-first: el código no sale de tu red.</p>
      </div>
      <Badge variant="outline" class="gap-1.5"><Store class="size-3.5" /> {{ catalog.length }} addons</Badge>
    </div>

    <div class="grid gap-6 xl:grid-cols-[minmax(0,1.1fr)_minmax(0,0.9fr)]">
      <div class="space-y-4">
        <Card v-if="loading" class="p-5 space-y-3"><Skeleton class="h-5 w-40" /><Skeleton class="h-24 w-full" /><Skeleton class="h-24 w-full" /></Card>
        <template v-else>
          <button
            v-for="addon in catalog"
            :key="addon.id"
            class="w-full rounded-lg border bg-card p-5 text-left transition hover:border-primary/40"
            :class="selectedId === addon.id ? 'border-primary/40 ring-1 ring-primary/20' : 'border-border'"
            @click="selectedId = addon.id"
          >
            <div class="flex items-start gap-4">
              <div class="grid size-11 shrink-0 place-items-center rounded-xl border border-primary/20 bg-primary/10 text-primary">
                <Package class="size-5" />
              </div>
              <div class="min-w-0 flex-1">
                <div class="flex flex-wrap items-start justify-between gap-3">
                  <div class="min-w-0">
                    <div class="flex flex-wrap items-center gap-2">
                      <h2 class="text-base font-semibold text-foreground">{{ addon.name }}</h2>
                      <Badge v-if="addon.featured" variant="success">Destacado</Badge>
                      <Badge variant="outline">{{ addon.category }}</Badge>
                      <Badge :variant="priceBadge(addon.pricing).variant">{{ priceBadge(addon.pricing).label }}</Badge>
                    </div>
                    <p class="mt-1 text-sm text-foreground/85">{{ addon.tagline }}</p>
                    <p class="mt-2 text-xs leading-5 text-muted-foreground">{{ addon.description }}</p>
                    <div class="mt-3 flex flex-wrap gap-1.5">
                      <span v-for="cap in addon.capabilities" :key="cap" class="rounded border border-border bg-muted/40 px-2 py-1 text-[10px] text-muted-foreground">{{ cap }}</span>
                    </div>
                  </div>
                  <div class="shrink-0">
                    <Button v-if="!installedSet.has(addon.id)" size="sm" :disabled="busyInstall === addon.id" @click.stop="installAddon(addon.id)">
                      <Loader2 v-if="busyInstall === addon.id" class="size-3.5 animate-spin" />
                      <Download v-else class="size-3.5" />
                      {{ busyInstall === addon.id ? 'Instalando…' : (addon.pricing.kind === 'free' ? 'Instalar' : 'Adquirir') }}
                    </Button>
                    <Button v-else variant="outline" size="sm" :disabled="busyInstall === addon.id" @click.stop="uninstallAddon(addon.id)">
                      <Loader2 v-if="busyInstall === addon.id" class="size-3.5 animate-spin" />
                      <Trash2 v-else class="size-3.5" />
                      Desinstalar
                    </Button>
                  </div>
                </div>
                <p class="mt-3 text-[11px] text-muted-foreground">Publisher: {{ addon.publisher }}</p>
              </div>
            </div>
          </button>
        </template>
      </div>

      <div class="space-y-4">
        <Card class="p-5">
          <div class="flex items-start justify-between gap-3">
            <div class="flex min-w-0 items-start gap-3">
              <div class="grid size-10 shrink-0 place-items-center rounded-xl border border-primary/20 bg-primary/10 text-primary">
                <Package class="size-5" />
              </div>
              <div class="min-w-0">
                <div class="flex flex-wrap items-center gap-2">
                  <h2 class="text-sm font-semibold">{{ selected?.name || 'Addon' }}</h2>
                  <Badge v-if="selected?.featured" variant="success">Destacado</Badge>
                  <Badge variant="muted">{{ selected?.category || 'Extensión' }}</Badge>
                </div>
                <p class="mt-2 text-xs leading-5 text-muted-foreground">
                  {{ selected?.description || 'Selecciona un addon del marketplace.' }}
                </p>
              </div>
            </div>
            <Badge :variant="selected && installedSet.has(selected.id) ? 'success' : 'warning'">{{ selected && installedSet.has(selected.id) ? 'Instalado' : 'No instalado' }}</Badge>
          </div>

          <div v-if="selected" class="mt-4 flex flex-wrap gap-1.5">
            <span v-for="cap in selected.capabilities" :key="cap" class="rounded border border-border bg-muted/40 px-2 py-1 text-[10px] text-muted-foreground">{{ cap }}</span>
          </div>

          <div v-if="selected?.id === 'rukito-review'" class="mt-4 rounded-md border border-border bg-[#0f1413] p-3 text-[11px] text-muted-foreground">
            <p class="font-medium text-foreground/90">Cómo funciona (MVP)</p>
            <ul class="mt-2 list-disc space-y-1 pl-4">
              <li>Revisa cambios del working tree (o archivos base si no hay cambios).</li>
              <li>Detecta riesgos de seguridad/calidad con referencia a archivo/línea.</li>
              <li>Acciones por hallazgo: <span class="text-foreground/80">Apply</span>, <span class="text-foreground/80">Reject</span>, <span class="text-foreground/80">Create draft PR</span>.</li>
            </ul>
            <p class="mt-2 text-[10px]">Motor local rule-based en este MVP. La conexión a proveedor IA queda configurable para el siguiente paso.</p>
          </div>

          <div class="mt-4 flex flex-wrap gap-2">
            <Button v-if="selected?.id === 'rukito-review'" size="sm" :disabled="!installedSet.has('rukito-review') || runningReview" @click="runReview">
              <Loader2 v-if="runningReview" class="size-3.5 animate-spin" />
              <Play v-else class="size-3.5" />
              {{ runningReview ? 'Analizando…' : 'Ejecutar review' }}
            </Button>
            <Button v-if="selected?.id === 'rukito-review'" variant="outline" size="sm" @click="configOpen = true">Configurar IA</Button>
            <Button v-if="selected && !installedSet.has(selected.id)" size="sm" :disabled="busyInstall===selected.id" @click="installAddon(selected.id)">
              <Download class="size-3.5" /> {{ selected.pricing.kind === 'free' ? 'Instalar' : 'Adquirir' }}
            </Button>
          </div>

          <p v-if="selected?.id === 'rukito-review'" class="mt-2 text-[11px] text-muted-foreground">
            Modo actual: <span class="text-foreground/80">{{ config.enabled && config.has_api_key ? `IA (${config.provider} / ${config.model || 'modelo no definido'})` : 'Motor local (sin API key)' }}</span>
            <span v-if="config.has_api_key"> · Key: {{ config.api_key_masked }}</span>
          </p>
          <p v-else class="mt-2 text-[11px] text-muted-foreground">Este addon está en catálogo. La ejecución se habilitará cuando su integración esté disponible.</p>
        </Card>

        <Card v-if="selected?.id === 'rukito-review'" class="overflow-hidden">
          <div class="border-b border-border px-5 py-4">
            <div class="flex items-center justify-between gap-3">
              <h2 class="text-sm font-semibold">Hallazgos</h2>
              <span class="text-xs text-muted-foreground">{{ review?.findings.length ?? 0 }}</span>
            </div>
            <p v-if="review" class="mt-1 text-xs text-muted-foreground">{{ review.summary }}</p>
          </div>

          <div v-if="!review" class="px-5 py-10 text-sm text-muted-foreground">
            Ejecuta un review para ver hallazgos con referencias de código y acciones.
          </div>

          <div v-else-if="!review.findings.length" class="px-5 py-10 text-sm text-muted-foreground">
            Sin hallazgos en el objetivo analizado.
          </div>

          <div v-else class="divide-y divide-border">
            <div v-for="f in review.findings" :key="f.id" class="px-5 py-4">
              <div class="flex flex-wrap items-start justify-between gap-3">
                <div class="min-w-0">
                  <div class="flex flex-wrap items-center gap-2">
                    <component :is="severityIcon(f.severity)" class="size-4" :class="f.severity==='critical' ? 'text-red-300' : f.severity==='warning' ? 'text-amber-300' : 'text-sky-300'" />
                    <p class="text-sm font-medium text-foreground">{{ f.title }}</p>
                    <Badge :variant="severityVariant(f.severity)">{{ f.severity }}</Badge>
                    <Badge variant="outline">{{ f.kind }}</Badge>
                    <Badge v-if="f.status !== 'open'" :variant="f.status==='applied' ? 'success' : f.status==='draft_pr' ? 'warning' : 'muted'">{{ f.status }}</Badge>
                  </div>
                  <p class="mt-2 text-xs leading-5 text-muted-foreground">{{ f.summary }}</p>
                  <div class="mt-2 inline-flex items-center gap-2 rounded border border-border bg-muted/30 px-2 py-1 text-[11px] text-muted-foreground">
                    <FileCode2 class="size-3.5" />
                    <span class="font-mono text-foreground/80">{{ f.file }}<span v-if="f.line">:{{ f.line }}</span></span>
                  </div>
                  <div class="mt-3 rounded-md border border-border/70 bg-[#0f1413] px-3 py-2">
                    <p class="text-[10px] font-semibold uppercase tracking-[0.08em] text-muted-foreground">Sugerencia</p>
                    <p class="mt-1 text-xs leading-5 text-foreground/85">{{ f.suggestion }}</p>
                  </div>
                </div>
              </div>
              <div class="mt-3 flex flex-wrap gap-2">
                <Button size="sm" variant="outline" :disabled="actionBusy===f.id || f.status!=='open'" @click="applyFinding(f)">
                  <Wand2 class="size-3.5" /> Apply
                </Button>
                <Button size="sm" variant="ghost" :disabled="actionBusy===f.id || f.status!=='open'" @click="rejectFinding(f)">
                  <XCircle class="size-3.5" /> Reject
                </Button>
                <Button size="sm" :disabled="actionBusy===f.id || f.status!=='open'" @click="createDraftPr(f)">
                  <GitPullRequest class="size-3.5" /> Create draft PR
                </Button>
              </div>
            </div>
          </div>
        </Card>
      </div>
    </div>

    <div v-if="configOpen" class="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" @click.self="configOpen = false">
      <div class="w-full max-w-lg rounded-xl border border-border bg-[#111615] p-5 shadow-2xl">
        <div class="flex items-start justify-between gap-3">
          <div>
            <h3 class="text-base font-semibold text-foreground">Configurar proveedor IA (Rukito Review)</h3>
            <p class="mt-1 text-xs text-muted-foreground">Guarda la configuración localmente en el repo. La API key se enmascara al mostrarla.</p>
          </div>
          <button class="rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs hover:bg-accent" @click="configOpen = false">Cerrar</button>
        </div>

        <div class="mt-4 space-y-3">
          <label class="block text-[11px] font-medium text-muted-foreground">
            <span class="mb-1.5 block">Provider</span>
            <select v-model="config.provider" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none">
              <option value="openai_compatible">OpenAI Compatible</option>
              <option value="anthropic">Anthropic (compatible)</option>
              <option value="custom">Custom</option>
            </select>
          </label>
          <label class="block text-[11px] font-medium text-muted-foreground">
            <span class="mb-1.5 block">Base URL</span>
            <input v-model="config.base_url" type="text" placeholder="https://api.openai.com/v1" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none" />
          </label>
          <label class="block text-[11px] font-medium text-muted-foreground">
            <span class="mb-1.5 block">Modelo</span>
            <input v-model="config.model" type="text" placeholder="gpt-4o-mini" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none" />
          </label>
          <label class="block text-[11px] font-medium text-muted-foreground">
            <span class="mb-1.5 block">API Key</span>
            <input v-model="apiKeyInput" type="password" :placeholder="config.has_api_key ? `Guardada (${config.api_key_masked || '****'}) - deja vacío para mantener` : 'sk-...'" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none" />
          </label>
          <label class="inline-flex items-center gap-2 text-xs text-muted-foreground">
            <input v-model="config.enabled" type="checkbox" />
            Habilitar modo IA (usa esta configuración cuando esté cableado el proveedor)
          </label>
        </div>

        <div class="mt-5 flex items-center justify-between gap-3">
          <p class="text-[11px] text-muted-foreground">MVP actual: el review funciona sin API key (motor local).</p>
          <Button size="sm" :disabled="configSaving" @click="saveConfig">
            <Loader2 v-if="configSaving" class="size-3.5 animate-spin" />
            {{ configSaving ? 'Guardando…' : 'Guardar configuración' }}
          </Button>
        </div>
      </div>
    </div>
  </div>
</template>
