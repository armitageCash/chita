<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { CheckCircle2, Clock3, Loader2, Play, XCircle, Save, RotateCcw, X, FileCode2, Pencil, Trash2 } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Button from '@/components/ui/Button.vue'
import Card from '@/components/ui/Card.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import Avatar from '@/components/ui/Avatar.vue'

type StepResult = { id?: string; name: string; status: string; exit_code?: number | null; log: string; started_at?: string | null; finished_at?: string | null; duration_ms?: number | null; needs?: string[] }
type ActionRun = { id: string; workflow: string; status: string; started_at: string; finished_at?: string | null; duration_ms?: number | null; triggered_by?: string | null; current_step?: string | null; steps: StepResult[] }
type RunnerHealth = { docker_available: boolean; docker_version?: string | null; docker_error?: string | null; runner: string; runner_status: string }

const workflows = ref<string[]>([])
const runs = ref<ActionRun[]>([])
const loading = ref(false)
const running = ref<string | null>(null)
const error = ref<string | null>(null)
const selectedRun = ref<ActionRun | null>(null)
const selectedStep = ref<StepResult | null>(null)
const workflowContent = ref('')
const workflowName = ref('')
const saving = ref(false)
const rerunning = ref(false)
const editingDef = ref(false)
const health = ref<RunnerHealth | null>(null)
const now = ref(Date.now())
let poll: number | null = null
let tick: number | null = null
const editPre = ref<HTMLElement | null>(null)
function syncEditScroll(e: Event) {
  const t = e.target as HTMLTextAreaElement
  if (editPre.value) { editPre.value.scrollTop = t.scrollTop; editPre.value.scrollLeft = t.scrollLeft }
}


// canvas pan/zoom
const pan = ref({ x: 40, y: 40 })
const zoom = ref(1)
const dragging = ref(false)
const dragStart = ref({ x: 0, y: 0, px: 0, py: 0 })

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

async function loadHealth() {
  try { health.value = await fetchJson<RunnerHealth>('/api/actions/health') } catch { /* ignore */ }
}


async function load() {
  loading.value = true
  error.value = null
  try {
    const [wf, rs] = await Promise.all([
      fetchJson<string[]>('/api/actions/workflows'),
      fetchJson<ActionRun[]>('/api/actions/runs'),
    ])
    workflows.value = wf
    runs.value = rs
    if (selectedRun.value) {
      const fresh = runs.value.find(r => r.id === selectedRun.value?.id)
      if (fresh) { selectedRun.value = fresh; if (selectedStep.value) selectedStep.value = fresh.steps.find(s => (s.id||s.name) === (selectedStep.value?.id||selectedStep.value?.name)) ?? selectedStep.value }
    } else if (runs.value.length) {
      selectedRun.value = runs.value[0]
    }
    if (selectedRun.value && !workflowName.value) await loadWorkflow(selectedRun.value.workflow)
    void loadHealth()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
  finally { loading.value = false }
}

async function loadWorkflow(name: string) {
  try {
    workflowName.value = name
    const res = await fetchJson<{name:string;content:string}>(`/api/actions/workflow?name=${encodeURIComponent(name)}`)
    workflowContent.value = res.content
  } catch { /* ignore */ }
}

async function saveWorkflow() {
  if (!workflowName.value) return
  saving.value = true
  try { await postJson('/api/actions/workflow', { name: workflowName.value, content: workflowContent.value }) }
  catch (e) { error.value = e instanceof Error ? e.message : String(e) }
  finally { saving.value = false }
}

async function runWorkflow(name: string) {
  running.value = name
  error.value = null
  try {
    const run = await postJson<ActionRun>('/api/actions/run', { workflow: name })
    selectedRun.value = run
    selectedStep.value = null
    await loadWorkflow(name)
    await load()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
  finally { running.value = null }
}

async function deleteRun(id: string) {
  if (!confirm('¿Eliminar esta ejecución?')) return
  try {
    await postJson<{ok:boolean}>('/api/actions/runs/delete', { run_id: id })
    if (selectedRun.value?.id === id) { selectedRun.value = null; selectedStep.value = null }
    await load()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
}

async function rerunStep() {
  if (!selectedRun.value || !selectedStep.value) return
  rerunning.value = true
  try {
    const run = await postJson<ActionRun>('/api/actions/rerun-step', { run_id: selectedRun.value.id, step_name: selectedStep.value.name })
    selectedRun.value = run
    selectedStep.value = run.steps[0] ?? null
    await load()
  } catch (e) { error.value = e instanceof Error ? e.message : String(e) }
  finally { rerunning.value = false }
}

function statusVariant(status: string): 'default' | 'success' | 'muted' | 'warning' | 'outline' {
  if (status === 'success') return 'success'
  if (status === 'failed' || status === 'blocked') return 'warning'
  if (status === 'running') return 'default'
  return 'muted'
}
function statusLabel(status: string) {
  return ({success:'Exitoso',failed:'Fallido',running:'Ejecutando',pending:'Pendiente',blocked:'Bloqueado',skipped:'Omitido'} as any)[status] || status
}
function fmtDate(v?: string|null){ if(!v) return '—'; const d=new Date(v); return Number.isNaN(d.getTime())?v:d.toLocaleString() }
function fmtDuration(ms?: number|null){ if(ms==null) return '—'; const s=Math.max(0,Math.floor(ms/1000)); const m=Math.floor(s/60); const rs=s%60; return m>0?`${m}m ${rs}s`:`${rs}s` }
function elapsed(run: ActionRun){ if(run.duration_ms!=null) return fmtDuration(run.duration_ms); const t=new Date(run.started_at).getTime(); if(Number.isNaN(t)) return '—'; return fmtDuration(now.value-t) }
function stepElapsed(step: StepResult){ if(step.duration_ms!=null) return fmtDuration(step.duration_ms); if(!step.started_at) return '—'; const t=new Date(step.started_at).getTime(); if(Number.isNaN(t)) return '—'; return fmtDuration(now.value-t) }

const hasRunning = computed(() => runs.value.some(r => r.status === 'running'))

type NodePos = { key: string; name: string; x: number; y: number; w: number; h: number; level: number; step: StepResult }
const graph = computed(() => {
  const run = selectedRun.value
  if (!run) return { nodes: [] as NodePos[], edges: [] as {from:NodePos,to:NodePos}[], width: 800, height: 400 }
  const steps = run.steps
  const keyOf = (s: StepResult) => s.id || s.name
  const byKey = new Map<string, StepResult>()
  for (const s of steps) { byKey.set(keyOf(s), s); byKey.set(s.name, s) }
  const levels = new Map<string, number>()
  const getLevel = (k: string, stack: Set<string> = new Set()): number => {
    if (levels.has(k)) return levels.get(k)!
    if (stack.has(k)) return 0
    stack.add(k)
    const s = byKey.get(k)
    const needs = (s?.needs || []).filter(n => byKey.has(n))
    const lvl = needs.length ? Math.max(...needs.map(n => getLevel(n, stack))) + 1 : 0
    levels.set(k, lvl)
    return lvl
  }
  steps.forEach(s => getLevel(keyOf(s)))
  const groups = new Map<number, StepResult[]>()
  for (const s of steps) {
    const l = levels.get(keyOf(s)) || 0
    if (!groups.has(l)) groups.set(l, [])
    groups.get(l)!.push(s)
  }
  const nodeW = 220, nodeH = 84, gapX = 140, gapY = 34
  const nodes: NodePos[] = []
  for (const [level, items] of Array.from(groups.entries()).sort((a,b)=>a[0]-b[0])) {
    items.forEach((s, idx) => {
      nodes.push({ key: keyOf(s), name: s.name, x: 40 + level * (nodeW + gapX), y: 40 + idx * (nodeH + gapY), w: nodeW, h: nodeH, level, step: s })
    })
  }
  const pos = new Map<string, NodePos>()
  for (const n of nodes) { pos.set(n.key, n); pos.set(n.name, n) }
  const edges: {from:NodePos,to:NodePos}[] = []
  for (const n of nodes) {
    for (const dep of (n.step.needs || [])) {
      const from = pos.get(dep)
      if (from) edges.push({ from, to: n })
    }
  }
  const width = Math.max(800, ...nodes.map(n => n.x + n.w + 120))
  const height = Math.max(320, ...nodes.map(n => n.y + n.h + 120))
  return { nodes, edges, width, height }
})

function edgePath(e:{from:NodePos,to:NodePos}) {
  const x1 = e.from.x + e.from.w, y1 = e.from.y + e.from.h/2
  const x2 = e.to.x, y2 = e.to.y + e.to.h/2
  const dx = Math.max(40, (x2-x1)/2)
  return `M ${x1} ${y1} C ${x1+dx} ${y1}, ${x2-dx} ${y2}, ${x2} ${y2}`
}

function onPointerDown(ev: PointerEvent) {
  if ((ev.target as HTMLElement)?.closest?.('[data-node]')) return
  dragging.value = true
  dragStart.value = { x: ev.clientX, y: ev.clientY, px: pan.value.x, py: pan.value.y }
  ;(ev.currentTarget as HTMLElement).setPointerCapture?.(ev.pointerId)
}
function onPointerMove(ev: PointerEvent) {
  if (!dragging.value) return
  pan.value = { x: dragStart.value.px + (ev.clientX - dragStart.value.x), y: dragStart.value.py + (ev.clientY - dragStart.value.y) }
}
function onPointerUp() { dragging.value = false }
function onWheel(ev: WheelEvent) {
  ev.preventDefault()
  const delta = ev.deltaY > 0 ? -0.08 : 0.08
  zoom.value = Math.min(2, Math.max(0.4, +(zoom.value + delta).toFixed(2)))
}
function resetView() { pan.value = {x:40,y:40}; zoom.value = 1 }

function selectStep(step: StepResult) {
  selectedStep.value = step
  editingDef.value = false
}

function escapeHtml(s: string) {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;')
}
function highlightToml(src: string) {
  const lines = escapeHtml(src).split('\n')
  return lines.map((line) => {
    if (/^\s*#/.test(line)) return `<span class="text-muted-foreground/70">${line}</span>`
    const m = line.match(/^(\s*)(\[[^\]]+\]|[A-Za-z0-9_.-]+)(\s*=\s*)(.*)$/)
    if (m) {
      const [, indent, key, eq, rest] = m
      let val = rest
      if (/^".*"$/.test(rest) || /^'.*'$/.test(rest)) val = `<span class="text-emerald-300">${rest}</span>`
      else if (/^(true|false)$/.test(rest.trim())) val = `<span class="text-amber-300">${rest}</span>`
      else if (/^[0-9]+$/.test(rest.trim())) val = `<span class="text-sky-300">${rest}</span>`
      else if (/^\[.*\]$/.test(rest.trim())) val = `<span class="text-violet-300">${rest}</span>`
      const keyCls = key.startsWith('[') ? 'text-sky-300' : 'text-primary'
      return `${indent}<span class="${keyCls}">${key}</span><span class="text-muted-foreground">${eq}</span>${val}`
    }
    return line
  }).join('\n')
}
const highlightedWorkflow = computed(() => highlightToml(workflowContent.value || ''))

const selectedStepDefinition = computed(() => {
  if (!selectedStep.value) return ''
  const name = selectedStep.value.name
  const src = workflowContent.value || ''
  // try to extract [jobs.<id>] or [jobs.<name>] block matching by name line or header
  const blocks = src.split(/\n(?=\[jobs\.)/g)
  for (const b of blocks) {
    const header = b.match(/^\[jobs\.([^\]]+)\]/)
    if (!header) continue
    const id = header[1].trim()
    const nameMatch = b.match(/^\s*name\s*=\s*"([^"]+)"/m)
    const jobName = nameMatch ? nameMatch[1] : id
    if (jobName === name || id === name) return b.trim()
  }
  // legacy steps: try to find [[steps]] block containing name = "..."
  const stepBlocks = src.split(/\n(?=\[\[steps\]\])/g)
  for (const b of stepBlocks) {
    if (b.includes(`name = "${name}"`)) return b.trim()
  }
  return ''
})
const highlightedStepDef = computed(() => highlightToml(selectedStepDefinition.value || '# (no se encontró bloque del job en el workflow)'))

watch(selectedRun, (r) => { if (r) loadWorkflow(r.workflow) })

onMounted(async () => {
  await load()
  poll = window.setInterval(async () => { if (hasRunning.value || running.value) await load() }, 2000)
  tick = window.setInterval(() => { now.value = Date.now() }, 1000)
})
onBeforeUnmount(() => { if (poll) window.clearInterval(poll); if (tick) window.clearInterval(tick) })
</script>

<template>
  <div class="space-y-6">
    <div class="flex items-end justify-between gap-4">
      <div>
        <p class="mb-2 text-[11px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">CI/CD local</p>
        <h1 class="text-2xl font-semibold tracking-tight">Actions</h1>
        <p class="mt-2 text-sm text-muted-foreground">Grafo de jobs (DAG por <span class="font-mono">needs</span>), progreso en vivo y detalle por step.</p>
      </div>
      <Button variant="outline" size="sm" @click="load">Actualizar</Button>
    </div>

    <div class="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-card/50 px-4 py-2.5 text-xs">
      <span class="font-medium text-muted-foreground">Runners</span>
      <span class="text-border">|</span>
      <span class="inline-flex items-center gap-2">
        <span class="size-2 rounded-full" :class="health?.docker_available ? 'bg-primary' : 'bg-amber-400'"></span>
        <span :class="health?.docker_available ? 'text-foreground' : 'text-amber-300'">Docker {{ health?.docker_available ? 'disponible' : 'no disponible' }}</span>
      </span>
      <span v-if="health?.docker_version" class="rounded border border-border bg-muted px-1.5 py-0.5 font-mono text-[10px] text-muted-foreground">v{{ health.docker_version }}</span>
      <span v-if="health?.docker_error && !health?.docker_available" class="truncate text-[11px] text-muted-foreground/80">· {{ health.docker_error }}</span>
      <span class="text-border">|</span>
      <span class="inline-flex items-center gap-2">
        <span class="size-2 rounded-full" :class="health?.runner_status === 'ready' ? 'bg-primary' : 'bg-muted-foreground/50'"></span>
        <span class="text-muted-foreground">{{ health?.runner || 'local-docker' }}: {{ health?.runner_status === 'ready' ? 'listo' : 'offline' }}</span>
      </span>
    </div>

    <p v-if="error" class="rounded-md border border-red-400/20 bg-red-400/10 px-4 py-3 text-sm text-red-300">{{ error }}</p>

    <div class="grid gap-6 xl:grid-cols-[320px_minmax(0,1fr)]">
      <div class="space-y-6">
        <Card class="overflow-hidden">
          <div class="border-b border-border px-5 py-4"><h2 class="text-sm font-semibold">Workflows</h2></div>
          <div v-if="loading && !workflows.length" class="px-5 py-5 space-y-3"><Skeleton class="h-10 w-full" /><Skeleton class="h-10 w-full" /></div>
          <div v-else-if="workflows.length" class="divide-y divide-border">
            <div v-for="wf in workflows" :key="wf" class="flex items-center justify-between gap-3 px-4 py-3">
              <div class="min-w-0"><p class="truncate font-mono text-sm text-foreground">{{ wf }}</p></div>
              <button class="inline-flex items-center gap-1.5 rounded-md border border-primary/40 bg-primary/10 px-2.5 py-1.5 text-xs font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="running===wf" @click="runWorkflow(wf)">
                <Loader2 v-if="running===wf" class="size-3.5 animate-spin" /><Play v-else class="size-3.5" />Run
              </button>
            </div>
          </div>
          <div v-else class="px-5 py-8 text-sm text-muted-foreground">Sin workflows.</div>
        </Card>

        <Card class="overflow-hidden">
          <div class="border-b border-border px-5 py-4"><h2 class="text-sm font-semibold">Ejecuciones</h2></div>
          <div v-if="runs.length" class="divide-y divide-border max-h-[420px] overflow-auto">
            <div v-for="r in runs" :key="r.id" class="group flex w-full items-start gap-2 px-4 py-3 hover:bg-muted/40" :class="selectedRun?.id===r.id ? 'bg-muted/30' : ''">
              <button class="min-w-0 flex-1 text-left" @click="selectedRun=r; selectedStep=null">
                <div class="flex items-center justify-between gap-2">
                  <span class="truncate text-sm font-medium text-foreground">{{ r.workflow }}</span>
                  <Badge :variant="statusVariant(r.status)">{{ statusLabel(r.status) }}</Badge>
                </div>
                <div class="mt-1 flex items-center gap-2 text-[11px] text-muted-foreground min-w-0">
                  <span class="font-mono">{{ r.id.slice(0,8) }}</span>
                  <span>·</span>
                  <Avatar v-if="r.triggered_by" :name="r.triggered_by" size="sm" />
                  <span class="truncate">{{ r.triggered_by || '-' }}</span>
                  <span>·</span>
                  <span>{{ elapsed(r) }}</span>
                </div>
              </button>
              <button class="mt-1 shrink-0 rounded-md border border-border bg-muted p-1.5 text-muted-foreground hover:text-red-300" title="Eliminar ejecución" @click.stop="deleteRun(r.id)">
                <Trash2 class="size-3.5" />
              </button>
            </div>
          </div>
          <div v-else class="px-5 py-8 text-sm text-muted-foreground">Sin runs.</div>
        </Card>
      </div>

      <div class="space-y-4">
        <Card class="overflow-hidden">
          <div class="flex flex-wrap items-center justify-between gap-3 border-b border-border px-5 py-4">
            <div>
              <h2 class="text-sm font-semibold">Pipeline (canvas)</h2>
              <p v-if="selectedRun" class="mt-1 text-xs text-muted-foreground">{{ selectedRun.workflow }} · {{ selectedRun.triggered_by || 'sin autor' }} · {{ fmtDate(selectedRun.started_at) }} · {{ elapsed(selectedRun) }}</p>
            </div>
            <div class="flex items-center gap-2 text-xs">
              <button class="rounded-md border border-border bg-muted px-2.5 py-1.5 hover:bg-accent" @click="zoom=Math.max(0.4, +(zoom-0.1).toFixed(2))">-</button>
              <span class="w-10 text-center text-muted-foreground">{{ Math.round(zoom*100) }}%</span>
              <button class="rounded-md border border-border bg-muted px-2.5 py-1.5 hover:bg-accent" @click="zoom=Math.min(2, +(zoom+0.1).toFixed(2))">+</button>
              <button class="rounded-md border border-border bg-muted px-2.5 py-1.5 hover:bg-accent" @click="resetView">Reset</button>
            </div>
          </div>

          <div v-if="!selectedRun" class="px-5 py-10 text-sm text-muted-foreground">Selecciona una ejecución.</div>
          <div v-else class="relative h-[520px] overflow-hidden bg-[#0a0f0e] cursor-grab active:cursor-grabbing" @pointerdown="onPointerDown" @pointermove="onPointerMove" @pointerup="onPointerUp" @pointerleave="onPointerUp" @wheel="onWheel">
            <div class="absolute inset-0" :style="{backgroundImage:'radial-gradient(circle at 1px 1px, rgba(255,255,255,0.05) 1px, transparent 0)', backgroundSize:`${24*zoom}px ${24*zoom}px`, backgroundPosition:`${pan.x}px ${pan.y}px`}"></div>
            <div class="absolute left-0 top-0 origin-top-left" :style="{transform:`translate(${pan.x}px, ${pan.y}px) scale(${zoom})`, width: graph.width+'px', height: graph.height+'px'}">
              <svg class="absolute left-0 top-0 pointer-events-none" :width="graph.width" :height="graph.height" :viewBox="`0 0 ${graph.width} ${graph.height}`">
                <defs>
                  <marker id="arrow" markerWidth="6" markerHeight="6" refX="5" refY="3" orient="auto"><path d="M0,0 L6,3 L0,6 z" fill="#6b8f86" /></marker>
                </defs>
                <path v-for="(e,i) in graph.edges" :key="i" :d="edgePath(e)" fill="none" stroke="#6b8f86" stroke-opacity="0.7" stroke-width="1.25" marker-end="url(#arrow)" />
              </svg>

              <button v-for="n in graph.nodes" :key="n.key" data-node="1" type="button" class="absolute rounded-xl border text-left shadow-lg transition" :style="{left:n.x+'px', top:n.y+'px', width:n.w+'px', height:n.h+'px'}"
                :class="[
                  n.step.status==='success' ? 'border-primary/40 bg-[#10211a]' :
                  n.step.status==='failed' ? 'border-amber-400/40 bg-[#211a10]' :
                  n.step.status==='running' ? 'border-primary/60 bg-[#10231c] ring-2 ring-primary/20' :
                  n.step.status==='blocked' ? 'border-red-400/30 bg-[#1d1414] opacity-80' :
                  'border-border bg-[#121817]'
                , selectedStep?.name===n.name ? 'ring-2 ring-primary/40' : '']"
                @click.stop="selectStep(n.step)">
                <div class="flex items-start gap-2 px-3 py-3">
                  <Loader2 v-if="n.step.status==='running'" class="mt-0.5 size-4 shrink-0 animate-spin text-primary" />
                  <CheckCircle2 v-else-if="n.step.status==='success'" class="mt-0.5 size-4 shrink-0 text-primary" />
                  <XCircle v-else-if="n.step.status==='failed' || n.step.status==='blocked'" class="mt-0.5 size-4 shrink-0 text-amber-300" />
                  <Clock3 v-else class="mt-0.5 size-4 shrink-0 text-muted-foreground" />
                  <div class="min-w-0">
                    <p class="truncate text-sm font-medium text-foreground">{{ n.step.name }}</p>
                    <p class="mt-1 text-[11px] text-muted-foreground">{{ statusLabel(n.step.status) }} · {{ stepElapsed(n.step) }}</p>
                    <div v-if="n.step.needs?.length" class="mt-2 flex flex-wrap gap-1">
                      <span v-for="dep in n.step.needs" :key="dep" class="inline-flex items-center rounded-full border border-sky-400/25 bg-sky-400/10 px-1.5 py-0.5 text-[9px] font-medium text-sky-200">depende: {{ dep }}</span>
                    </div>
                  </div>
                </div>
              </button>
            </div>
          </div>
        </Card>
      </div>
    </div>

    <!-- Sidebar -->
    <div v-if="selectedStep && selectedRun" class="fixed inset-y-0 right-0 z-40 w-full max-w-[560px] border-l border-border bg-[#0c1110] shadow-2xl">
      <div class="flex h-full flex-col">
        <div class="flex items-start justify-between gap-3 border-b border-border px-5 py-4">
          <div>
            <p class="text-[10px] font-semibold uppercase tracking-[0.16em] text-muted-foreground">Step</p>
            <h3 class="mt-1 text-lg font-semibold text-foreground">{{ selectedStep.name }}</h3>
            <div class="mt-2 flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
              <Badge :variant="statusVariant(selectedStep.status)">{{ statusLabel(selectedStep.status) }}</Badge>
              <span>{{ stepElapsed(selectedStep) }}</span>
              <span v-if="selectedStep.exit_code !== null && selectedStep.exit_code !== undefined">exit {{ selectedStep.exit_code }}</span>
            </div>
          </div>
          <button class="rounded-md border border-border bg-muted p-2 hover:bg-accent" @click="selectedStep=null"><X class="size-4" /></button>
        </div>

        <div class="flex-1 space-y-5 overflow-auto px-5 py-5">
          <div class="flex gap-2">
            <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-xs font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="rerunning" @click="rerunStep">
              <RotateCcw class="size-3.5" :class="rerunning ? 'animate-spin' : ''" /> Rerun este job
            </button>
          </div>

          <div>
            <p class="mb-2 text-xs font-medium text-muted-foreground">Log</p>
            <pre class="max-h-56 overflow-auto whitespace-pre-wrap rounded-md border border-border bg-[#0a0f0e] p-3 text-[11px] leading-relaxed text-muted-foreground">{{ selectedStep.log || '(sin salida)' }}</pre>
          </div>

          <div>
            <p class="mb-2 text-xs font-medium text-muted-foreground">Definición del job ({{ selectedStep.name }})</p>
            <pre class="max-h-52 overflow-auto whitespace-pre-wrap rounded-md border border-border bg-[#0a0f0e] p-3 font-mono text-[11px] leading-relaxed text-foreground" v-html="highlightedStepDef"></pre>
          </div>

          <div>
            <div class="mb-2 flex items-center justify-between gap-3">
              <p class="text-xs font-medium text-muted-foreground inline-flex items-center gap-2"><FileCode2 class="size-3.5" />Workflow ({{ workflowName }}.toml)</p>
              <div class="flex items-center gap-2">
                <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs hover:bg-accent" @click="editingDef = !editingDef"><Pencil class="size-3.5" /> {{ editingDef ? 'Ver resaltado' : 'Editar inline' }}</button>
                <button class="inline-flex items-center gap-1.5 rounded-md border border-primary/40 bg-primary/10 px-2.5 py-1.5 text-xs text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="saving" @click="saveWorkflow"><Save class="size-3.5" /> {{ saving ? 'Guardando…' : 'Guardar' }}</button>
              </div>
            </div>
            <div v-if="editingDef" class="relative rounded-lg border border-border bg-[#0a0f0e] ring-primary/30 focus-within:ring-2">
              <pre ref="editPre" aria-hidden="true" class="pointer-events-none absolute inset-0 overflow-auto whitespace-pre-wrap p-3 font-mono text-[12px] leading-relaxed text-foreground" v-html="highlightedWorkflow"></pre>
              <textarea v-model="workflowContent" rows="16" spellcheck="false" @scroll="syncEditScroll" class="relative z-10 block w-full resize-y rounded-lg bg-transparent px-3 py-3 font-mono text-[12px] leading-relaxed text-transparent caret-[#3ecf8e] outline-none selection:bg-primary/30" />
            </div>
            <pre v-else class="max-h-72 overflow-auto whitespace-pre-wrap rounded-md border border-border bg-[#0a0f0e] p-3 font-mono text-[11px] leading-relaxed text-foreground" v-html="highlightedWorkflow"></pre>
            <p class="mt-2 text-[11px] text-muted-foreground">Edita inline y guarda para validar el TOML. El rerun usa la definición guardada del workflow.</p>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
