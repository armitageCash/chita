<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { RouterLink, RouterView, useRoute, useRouter } from 'vue-router'
import {
  Activity,
  Archive,
  BookOpen,
  Check,
  ChevronDown,
  CircleDot,
  Code2,
  Copy,
  GitBranch,
  GitCommitHorizontal,
  GitPullRequest,
  LayoutDashboard,
  LogOut,
  Package,
  Plus,
  Radio,
  RefreshCw,
  Search,
  Settings,
  Workflow,
  Bell,
  Tag,
  Rocket,
  Store,
} from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Button from '@/components/ui/Button.vue'
import Avatar from '@/components/ui/Avatar.vue'
import ToastHost from '@/components/ui/ToastHost.vue'
import { useDashboardStore } from '@/stores/dashboard'

const route = useRoute()
const router = useRouter()
const {
  overview,
  network,
  identityName,
  streamConnected,
  error,
  streamError,
  loading,
  searchQuery,
  connect,
  disconnect,
  reconnect,
  pullRequests,
  issues,
} = useDashboardStore()

const repositoryName = computed(() => overview.value?.repository ?? 'Cargando repositorio')

const splashDone = ref(false)
onMounted(() => {
  window.setTimeout(() => { splashDone.value = true }, 5000)
})

const knownBranchNames = ref<Set<string> | null>(null)
const newBranchAlert = ref<{ name: string; target?: string } | null>(null)

watch(
  () => (overview.value?.branches ?? []).map((b) => ({ name: b.name as string, target: b.target_commit as string })),
  (branches) => {
    const list = branches as Array<{ name: string; target: string }>
    const names = new Set<string>(list.map((b) => b.name))
    if (knownBranchNames.value === null) {
      knownBranchNames.value = names
      return
    }
    const added = list.filter((b) => !knownBranchNames.value!.has(b.name))
    knownBranchNames.value = names
    if (added.length > 0) {
      const b = added[added.length - 1]
      newBranchAlert.value = { name: b.name, target: b.target }
    }
  },
  { deep: true }
)

function dismissBranchAlert() {
  newBranchAlert.value = null
}

function createPrFromBranch() {
  if (!newBranchAlert.value) return
  const source = newBranchAlert.value.name
  newBranchAlert.value = null
  void router.push({ path: '/pull-requests', query: { new: '1', source } })
}
const repositoryPath = computed(() => overview.value?.repository_path ?? '')
const repositoryUrl = computed(() => overview.value?.repository_url ?? (repositoryName.value ? `chita://${repositoryName.value}` : ''))
const pageTitle = computed(() => String(route.meta.title ?? 'Admin'))
const cloneOpen = ref(false)
const newRepoOpen = ref(false)
const userMenuOpen = ref(false)
const copiedField = ref<string | null>(null)
const cloneMenu = ref<HTMLElement | null>(null)
const userMenu = ref<HTMLElement | null>(null)
const newRepoMenu = ref<HTMLElement | null>(null)
const newRepoName = ref('')
const searchOpen = ref(false)
const searchWrap = ref<HTMLElement | null>(null)
const initWithReadme = ref(true)
const initFirstCommit = ref(true)
const initMainBranch = ref(true)
const notificationsOpen = ref(false)
const notifMenu = ref<HTMLElement | null>(null)
const activityItems = ref<Array<{id:string; kind:string; summary:string; ts:string; actor?:string|null}>>([])
const notifLastSeen = ref<string>(localStorage.getItem('chita:notif:lastSeen') || '')
const unreadCount = computed(() => {
  if (!notifLastSeen.value) return Math.min(activityItems.value.length, 99)
  const idx = activityItems.value.findIndex(e => e.ts === notifLastSeen.value || e.id === notifLastSeen.value)
  if (idx === -1) return Math.min(activityItems.value.length, 99)
  return idx
})
async function loadNotifications() {
  try {
    const res = await fetch('/api/activity')
    if (!res.ok) return
    const data = await res.json()
    const items = Array.isArray(data) ? data : (data.items || data.events || [])
    activityItems.value = items.slice(0, 20).map((e:any) => ({
      id: String(e.id || e.ts || Math.random()),
      kind: String(e.kind || e.type || 'evento'),
      summary: String(e.summary || e.message || e.kind || 'Actividad'),
      ts: String(e.ts || e.created_at || ''),
      actor: e.actor || e.author || null,
    }))
  } catch {}
}
function toggleNotifications() {
  notificationsOpen.value = !notificationsOpen.value
  if (notificationsOpen.value) {
    cloneOpen.value = false; userMenuOpen.value = false; newRepoOpen.value = false; searchOpen.value = false
    void loadNotifications()
  }
}
function markNotificationsRead() {
  const first = activityItems.value[0]
  if (first) {
    notifLastSeen.value = first.ts || first.id
    localStorage.setItem('chita:notif:lastSeen', notifLastSeen.value)
  }
}
function openActivityCenter() {
  markNotificationsRead()
  notificationsOpen.value = false
  void router.push('/activity')
}

async function copyText(value: string, field: string) {
  if (!value) return
  try {
    await navigator.clipboard.writeText(value)
  } catch {
    const area = document.createElement('textarea')
    area.value = value
    area.style.position = 'fixed'
    area.style.opacity = '0'
    document.body.appendChild(area)
    area.select()
    document.execCommand('copy')
    document.body.removeChild(area)
  }
  copiedField.value = field
  window.setTimeout(() => {
    if (copiedField.value === field) copiedField.value = null
  }, 1500)
}

function toggleClone() {
  cloneOpen.value = !cloneOpen.value
  if (cloneOpen.value) { userMenuOpen.value = false; newRepoOpen.value = false }
}
function toggleUserMenu() {
  userMenuOpen.value = !userMenuOpen.value
  if (userMenuOpen.value) { cloneOpen.value = false; newRepoOpen.value = false }
}
function toggleNewRepo() {
  newRepoOpen.value = !newRepoOpen.value
  if (newRepoOpen.value) { cloneOpen.value = false; userMenuOpen.value = false }
}

function handleDocumentClick(event: MouseEvent) {
  const target = event.target as Node | null
  if (cloneOpen.value && cloneMenu.value && target && !cloneMenu.value.contains(target)) cloneOpen.value = false
  if (userMenuOpen.value && userMenu.value && target && !userMenu.value.contains(target)) userMenuOpen.value = false
  if (newRepoOpen.value && newRepoMenu.value && target && !newRepoMenu.value.contains(target)) newRepoOpen.value = false
  if (searchOpen.value && searchWrap.value && target && !searchWrap.value.contains(target)) searchOpen.value = false
  if (notificationsOpen.value && notifMenu.value && target && !notifMenu.value.contains(target)) notificationsOpen.value = false
}

function handleDocumentKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') { cloneOpen.value = false; userMenuOpen.value = false; newRepoOpen.value = false; searchOpen.value = false; notificationsOpen.value = false }
}

async function logout() {
  try { await fetch('/api/auth/logout', { method: 'POST' }) } catch {}
  window.location.reload()
}

const initCommands = computed(() => {
  const name = newRepoName.value.trim() || 'mi-repo'
  const lines: string[] = []
  lines.push(`chita init ${name}`)
  lines.push(`cd ${name}`)
  lines.push(`chita identity create mi-identidad`)
  lines.push(`chita identity use mi-identidad`)
  if (initWithReadme.value) {
    lines.push('')
    lines.push('# README inicial')
    lines.push(`echo "# ${name}" > README.md`)
  }
  if (initFirstCommit.value) {
    lines.push('')
    lines.push('# Primer commit')
    if (initWithReadme.value) {
      lines.push('chita add README.md')
    } else {
      lines.push('# crea archivos y luego agregalos')
      lines.push('chita add .')
    }
    lines.push('chita commit -m "Initial commit"')
  }
  if (initMainBranch.value) {
    lines.push('')
    lines.push('# Rama principal')
    lines.push('chita branch -M main')
  }
  lines.push('')
  lines.push('# Abrir panel local')
  lines.push('chita --dashboard --repo .')
  return lines.join('\n')
})

type SearchItem = { kind: string; label: string; hint?: string; to: string }
const searchResults = computed<SearchItem[]>(() => {
  const q = searchQuery.value.trim().toLowerCase()
  if (q.length < 2) return []
  const out: SearchItem[] = []
  for (const b of overview.value?.branches ?? []) {
    if (b.name.toLowerCase().includes(q)) out.push({ kind: 'Rama', label: b.name, hint: b.is_current ? 'actual' : undefined, to: '/branches' })
  }
  for (const c of overview.value?.commits ?? []) {
    const hay = `${c.short_id} ${c.message} ${c.author}`.toLowerCase()
    if (hay.includes(q)) out.push({ kind: 'Commit', label: c.message, hint: c.short_id, to: `/commits/${c.id}` })
  }
  for (const pr of (pullRequests.value ?? [])) {
    const hay = `${pr.title} ${pr.source_branch} ${pr.target_branch} ${pr.author}`.toLowerCase()
    if (hay.includes(q)) out.push({ kind: 'PR', label: pr.title, hint: `${pr.source_branch} -> ${pr.target_branch}`, to: `/pull-requests/${pr.id}` })
  }
  for (const issue of (issues.value ?? [])) {
    const hay = `${issue.title} ${issue.author} ${(issue.labels || []).join(' ')}`.toLowerCase()
    if (hay.includes(q)) out.push({ kind: 'Issue', label: issue.title, hint: issue.status, to: `/issues/${issue.id}` })
  }
  const files = [...(overview.value?.staged ?? []).map(f => f.path), ...(overview.value?.unstaged ?? []).map(f => f.path), ...(overview.value?.untracked ?? [])]
  for (const f of files) {
    if (f.toLowerCase().includes(q)) out.push({ kind: 'Archivo', label: f, hint: 'arbol de trabajo', to: `/code?path=${encodeURIComponent(f)}` })
  }
  const seen = new Set<string>()
  return out.filter(it => { const k = it.kind + '|' + it.to + '|' + it.label; if (seen.has(k)) return false; seen.add(k); return true }).slice(0, 12)
})

function goSearch(item: SearchItem) {
  searchOpen.value = false
  searchQuery.value = ''
  void router.push(item.to)
}

onMounted(() => { void loadNotifications(); window.setInterval(() => { void loadNotifications() }, 30000) })

const navigation = [
  { label: 'Resumen', path: '/', icon: LayoutDashboard, group: 'Inicio' },
  { label: 'Repositorios', path: '/workspace', icon: BookOpen, group: 'Inicio' },
  { label: 'Archivos', path: '/code', icon: Code2, group: 'Repositorio' },
  { label: 'Commits', path: '/commits', icon: GitCommitHorizontal, group: 'Repositorio' },
  { label: 'Ramas', path: '/branches', icon: GitBranch, group: 'Repositorio' },
  { label: 'Actividad', path: '/activity', icon: Activity, group: 'Colaboracion' },
  { label: 'Nodos conectados', path: '/nodes', icon: Radio, group: 'Colaboracion' },
  { label: 'Pull requests', path: '/pull-requests', icon: GitPullRequest, group: 'Forge' },
  { label: 'Issues', path: '/issues', icon: CircleDot, group: 'Forge' },
  { label: 'Actions', path: '/actions', icon: Workflow, group: 'Forge' },
  { label: 'Releases', path: '/releases', icon: Rocket, group: 'Forge' },
  { label: 'Tags', path: '/tags', icon: Tag, group: 'Forge' },
  { label: 'Artefactos', path: '/artifacts', icon: Package, group: 'Forge' },
  { label: 'Marketplace', path: '/marketplace', icon: Store, group: 'Extensiones' },
  { label: 'Configuracion', path: '/settings', icon: Settings, group: 'Administracion' },
]
const groups = ['Inicio', 'Repositorio', 'Colaboracion', 'Forge', 'Extensiones', 'Administracion']

function isActive(path: string) {
  return route.path === path
}

function networkStatus() {
  if (network.value?.state === 'connected') return 'NetBird conectado'
  if (network.value?.state === 'connecting') return 'Conectando a NetBird'
  if (network.value?.state === 'error') return 'Error de NetBird'
  if (network.value?.message === 'a private NetBird listen address is required') {
    return 'NetBird sin configurar'
  }
  if (network.value?.message === 'No default CHITA identity is configured') {
    return 'Falta identidad CHITA'
  }
  return 'Comprobando NetBird'
}

onMounted(() => {
  connect()
  document.addEventListener('click', handleDocumentClick)
  document.addEventListener('keydown', handleDocumentKeydown)
})
onBeforeUnmount(() => {
  disconnect()
  document.removeEventListener('click', handleDocumentClick)
  document.removeEventListener('keydown', handleDocumentKeydown)
})
</script>

<template>
  <div v-if="!splashDone" class="fixed inset-0 z-[100] flex items-center justify-center bg-[#0a0d0c]">
    <div class="flex flex-col items-center gap-5 px-6 text-center">
      <div class="relative">
        <div class="absolute inset-0 rounded-3xl bg-primary/20 blur-2xl animate-pulse"></div>
        <img src="/icons/icon-192.png" alt="Chita" class="relative size-24 rounded-3xl border border-primary/30 bg-[#111] object-contain shadow-2xl" />
      </div>
      <div>
        <div class="text-[28px] font-black uppercase tracking-[0.28em] text-foreground">CHITA</div>
        <p class="mt-2 text-sm text-muted-foreground">Cargando tu espacio de trabajo...</p>
      </div>
      <div class="mt-2 h-1.5 w-48 overflow-hidden rounded-full bg-border/70">
        <div class="h-full w-1/2 rounded-full bg-primary animate-[splashbar_1.2s_ease-in-out_infinite]"></div>
      </div>
    </div>
  </div>

  <div v-else class="min-h-screen bg-background lg:flex">
    <aside class="sticky top-0 hidden h-screen w-[252px] shrink-0 flex-col border-r border-border bg-[#0a0d0c] lg:flex">
      <div class="flex h-[76px] items-center justify-center gap-3 border-b border-border px-5">
        <img src="/icons/icon-96.png" alt="Chita" class="size-10 rounded-xl border border-border/60 bg-[#111] object-contain" />
        <div class="min-w-0">
          <div class="text-[18px] font-black uppercase tracking-[0.22em] text-foreground">CHITA</div>
        </div>
      </div>

      <div class="px-4 py-4">
        <div class="rounded-md border border-border bg-card px-3 py-2.5">
          <p class="mb-2 text-[10px] font-semibold uppercase tracking-[0.14em] text-muted-foreground">Network status</p>
          <Badge :variant="streamConnected ? 'success' : 'warning'" class="inline-flex items-center gap-1.5">
            <span class="size-1.5 rounded-full" :class="streamConnected ? 'bg-primary' : 'bg-amber-300'" />
            {{ streamConnected ? 'Online' : 'Reconectando' }}
          </Badge>
        </div>
      </div>

      <nav class="flex-1 space-y-5 overflow-y-auto px-3 pb-5">
        <section v-for="group in groups" :key="group">
          <h2 class="mb-2 px-2 text-[10px] font-semibold uppercase tracking-[0.15em] text-muted-foreground">
            {{ group }}
          </h2>
          <div class="space-y-1">
            <RouterLink
              v-for="item in navigation.filter((link) => link.group === group)"
              :key="item.path"
              :to="item.path"
              class="group flex items-center gap-3 rounded-md border-l-2 px-2.5 py-2 text-[13px] transition-colors"
              :class="isActive(item.path)
                ? 'border-primary bg-primary/10 font-medium text-foreground'
                : 'border-transparent text-muted-foreground hover:bg-muted hover:text-foreground'"
            >
              <component :is="item.icon" class="size-4 shrink-0" />
              <span class="flex-1">{{ item.label }}</span>
              <span
                v-if="item.path === '/activity' && streamConnected"
                class="size-1.5 rounded-full bg-primary shadow-[0_0_8px_#3ecf8e]"
                aria-label="Actividad en vivo"
              />
              <Archive v-if="item.path === '/artifacts'" class="size-3 text-muted-foreground/70" />
            </RouterLink>
          </div>
        </section>
      </nav>

      <div class="border-t border-border p-4">
        <div class="flex items-center justify-between text-xs">
          <span class="font-medium">Red privada</span>
          <span
            class="size-2 rounded-full"
            :class="network?.state === 'connected' ? 'bg-primary shadow-[0_0_8px_#3ecf8e]' : 'bg-amber-400'"
          />
        </div>
        <div class="mt-1 truncate text-[11px] text-muted-foreground">{{ networkStatus() }}</div>
      </div>
    </aside>

    <div class="min-w-0 flex-1">
      <header class="sticky top-0 z-20 border-b border-border bg-[#0c0f0e]/95 backdrop-blur">
        <div class="flex h-[68px] items-center justify-between gap-4 px-4 sm:px-6 lg:px-8">
          <div class="flex min-w-0 items-center gap-3">
            <div class="grid size-8 shrink-0 place-items-center rounded-lg border border-primary/30 bg-primary/10 text-primary lg:hidden">
              <GitBranch class="size-4" />
            </div>
            <div class="hidden min-w-0 sm:block">
              <div class="truncate text-sm font-medium">{{ pageTitle }}</div>
            </div>
            <div ref="searchWrap" class="relative block w-[min(42vw,380px)] sm:ml-4">
              <Search class="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-muted-foreground" />
              <input
                v-model="searchQuery"
                aria-label="Buscar commits, ramas y archivos"
                class="h-9 w-full rounded-md border border-border bg-card pl-9 pr-3 text-xs text-foreground outline-none placeholder:text-muted-foreground focus:border-primary/60 focus:ring-2 focus:ring-primary/10"
                placeholder="Buscar commits, ramas y archivos..."
                @focus="searchOpen = true"
                @input="searchOpen = true"
                @keydown.escape="searchOpen = false; (($event.target as HTMLInputElement).blur())"
              >
              <div v-if="searchOpen && searchQuery.trim().length >= 2" class="absolute left-0 right-0 top-full z-30 mt-2 overflow-hidden rounded-lg border border-border bg-[#111615] shadow-2xl">
                <div v-if="!searchResults.length" class="px-3 py-3 text-xs text-muted-foreground">Sin resultados para "{{ searchQuery }}".</div>
                <button
                  v-for="item in searchResults"
                  :key="item.kind + item.to + item.label"
                  class="flex w-full items-center gap-3 px-3 py-2.5 text-left hover:bg-muted/60"
                  @mousedown.prevent="goSearch(item)"
                >
                  <span class="shrink-0 rounded border border-border bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground">{{ item.kind }}</span>
                  <span class="min-w-0 flex-1 truncate text-xs text-foreground">{{ item.label }}</span>
                  <span v-if="item.hint" class="shrink-0 text-[10px] text-muted-foreground">{{ item.hint }}</span>
                </button>
              </div>
            </div>
          </div>
          <div class="flex shrink-0 items-center gap-2">
            <div ref="notifMenu" class="relative">
              <button class="relative inline-flex size-9 items-center justify-center rounded-md border border-border bg-card text-muted-foreground hover:text-foreground" aria-label="Notificaciones" :aria-expanded="notificationsOpen" aria-haspopup="menu" @click.stop="toggleNotifications">
                <Bell class="size-4" />
                <span v-if="unreadCount > 0" class="absolute -right-1 -top-1 grid min-w-[18px] place-items-center rounded-full bg-primary px-1 text-[10px] font-semibold leading-4 text-primary-foreground">{{ unreadCount > 9 ? '9+' : unreadCount }}</span>
              </button>
              <div v-if="notificationsOpen" class="absolute right-0 top-full z-30 mt-2 w-[min(92vw,380px)] rounded-lg border border-border bg-[#111615] shadow-2xl" role="menu" aria-label="Notificaciones">
                <div class="flex items-center justify-between gap-3 border-b border-border px-4 py-3">
                  <div>
                    <p class="text-sm font-semibold">Notificaciones</p>
                    <p class="text-[11px] text-muted-foreground">Scoped al repositorio actual</p>
                  </div>
                  <button class="text-[11px] text-primary hover:underline" @click="markNotificationsRead">Marcar leídas</button>
                </div>
                <div class="max-h-[320px] overflow-auto">
                  <div v-if="!activityItems.length" class="px-4 py-6 text-sm text-muted-foreground">No hay actividad reciente.</div>
                  <button v-for="item in activityItems" :key="item.id" class="flex w-full items-start gap-3 border-b border-border/60 px-4 py-3 text-left last:border-b-0 hover:bg-muted/40" @click="openActivityCenter">
                    <Avatar :name="item.actor || 'Sistema'" size="md" />
                    <div class="min-w-0 flex-1">
                      <div class="flex items-start justify-between gap-2">
                        <p class="text-xs text-foreground/90">{{ item.summary }}</p>
                        <span class="shrink-0 text-[10px] text-muted-foreground">{{ item.ts ? new Date(item.ts).toLocaleString() : '' }}</span>
                      </div>
                      <p class="mt-1 text-[10px] text-muted-foreground">{{ item.actor || 'Sistema' }}</p>
                    </div>
                  </button>
                </div>
                <div class="border-t border-border px-4 py-2.5">
                  <button class="text-xs text-primary hover:underline" @click="openActivityCenter">Abrir centro de actividad</button>
                </div>
              </div>
            </div>

            <div ref="cloneMenu" class="relative">
              <Button variant="default" size="sm" class="hidden sm:inline-flex" :aria-expanded="cloneOpen" aria-haspopup="menu" @click.stop="toggleClone">
                <Code2 class="size-3.5" />
                Clonar
                <ChevronDown class="size-3.5 opacity-80" />
              </Button>
              <div v-if="cloneOpen" class="absolute right-0 top-full z-30 mt-2 w-[min(92vw,460px)] rounded-lg border border-border bg-[#111615] p-4 shadow-2xl" role="menu" aria-label="Opciones para clonar">
                <div class="flex items-start justify-between gap-3">
                  <div>
                    <p class="text-sm font-semibold">Clonar repositorio</p>
                    <p class="mt-1 text-xs text-muted-foreground">Usa la URI del repositorio para clonarlo con Chita.</p>
                  </div>
                  <Badge variant="outline">URI</Badge>
                </div>

                <div class="mt-4 space-y-3">
                  <div>
                    <p class="mb-1.5 text-[11px] font-medium text-muted-foreground">URI de Chita</p>
                    <div class="flex items-center gap-2">
                      <input :value="repositoryUrl || 'Cargando…'" readonly class="h-9 min-w-0 flex-1 rounded-md border border-border bg-card px-3 font-mono text-xs text-foreground outline-none" aria-label="URI de Chita del repositorio">
                      <Button variant="outline" size="sm" class="shrink-0" :disabled="!repositoryUrl" @click="copyText(repositoryUrl, 'url')">
                        <component :is="copiedField === 'url' ? Check : Copy" class="size-3.5" />
                        {{ copiedField === 'url' ? 'Copiado' : 'Copiar' }}
                      </Button>
                    </div>
                  </div>
                </div>
              </div>
            </div>

            <div ref="newRepoMenu" class="relative">
              <Button variant="outline" size="sm" class="hidden sm:inline-flex" :aria-expanded="newRepoOpen" aria-haspopup="menu" @click.stop="toggleNewRepo">
                <Plus class="size-3.5" />
                Nuevo repo
              </Button>
              <div v-if="newRepoOpen" class="absolute right-0 top-full z-30 mt-2 w-[min(92vw,480px)] rounded-lg border border-border bg-[#111615] p-4 shadow-2xl" role="menu" aria-label="Crear nuevo repositorio">
                <div class="flex items-start justify-between gap-3">
                  <div>
                    <p class="text-sm font-semibold">Crear un nuevo repositorio</p>
                    <p class="mt-1 text-xs text-muted-foreground">Inicializa un repo Chita local y ábrelo en el dashboard.</p>
                  </div>
                  <Badge variant="outline">CLI</Badge>
                </div>
                <div class="mt-4 space-y-3">
                  <label class="block text-[11px] font-medium text-muted-foreground">
                    <span class="mb-1.5 block">Nombre del repositorio</span>
                    <input v-model="newRepoName" type="text" placeholder="mi-repo" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none focus:ring-2 focus:ring-primary/30" />
                  </label>

                  <div class="space-y-2 rounded-md border border-border bg-card/40 p-3">
                    <p class="text-[11px] font-medium text-muted-foreground">Inicialización</p>
                    <label class="flex items-center gap-2 text-xs text-foreground/90">
                      <input v-model="initWithReadme" type="checkbox" />
                      <span>Agregar README.md</span>
                    </label>
                    <label class="flex items-center gap-2 text-xs text-foreground/90">
                      <input v-model="initFirstCommit" type="checkbox" />
                      <span>Hacer el primer commit</span>
                    </label>
                    <label class="flex items-center gap-2 text-xs text-foreground/90">
                      <input v-model="initMainBranch" type="checkbox" />
                      <span>Nombrar rama principal como <code class="rounded bg-muted px-1 py-0.5 font-mono text-[10px] text-primary">main</code></span>
                    </label>
                  </div>

                  <div>
                    <p class="mb-1.5 text-[11px] font-medium text-muted-foreground">Comandos de inicio rápido</p>
                    <div class="relative rounded-md border border-border bg-[#0a0d0c] p-3">
                      <pre class="overflow-auto whitespace-pre-wrap pr-10 font-mono text-[11px] leading-5 text-foreground"><code>{{ initCommands }}</code></pre>
                      <button class="absolute right-2 top-2 rounded-md border border-border bg-card p-1.5 text-muted-foreground hover:text-foreground" title="Copiar comandos" @click="copyText(initCommands, 'init')">
                        <component :is="copiedField === 'init' ? Check : Copy" class="size-3.5" />
                      </button>
                    </div>
                  </div>
                  <p class="text-[11px] leading-5 text-muted-foreground">Copia y ejecuta estos comandos para crear el repositorio local y dejar listo el commit inicial.</p>
                </div>
              </div>
            </div>

            <div ref="userMenu" class="relative">
              <button class="inline-flex items-center gap-2 rounded-full border border-border bg-muted px-1.5 py-1 pr-2.5 text-xs text-foreground hover:border-primary/40" :aria-expanded="userMenuOpen" aria-haspopup="menu" aria-label="Menú de usuario" @click.stop="toggleUserMenu">
                <span class="grid size-7 place-items-center rounded-full bg-primary/15 text-[10px] font-semibold text-primary">{{ (identityName || 'CH').slice(0, 2).toUpperCase() }}</span>
                <span class="hidden max-w-[140px] truncate sm:block">{{ identityName || 'Sin identidad' }}</span>
                <ChevronDown class="hidden size-3.5 text-muted-foreground sm:block" />
              </button>
              <div v-if="userMenuOpen" class="absolute right-0 top-full z-30 mt-2 w-72 rounded-lg border border-border bg-[#111615] p-1.5 shadow-2xl" role="menu" aria-label="Opciones de usuario">
                <div class="px-3 py-3">
                  <div class="flex items-center gap-3">
                    <span class="grid size-10 place-items-center rounded-full bg-primary/15 text-xs font-semibold text-primary ring-1 ring-primary/20">{{ (identityName || 'CH').slice(0, 2).toUpperCase() }}</span>
                    <div class="min-w-0">
                      <p class="truncate text-sm font-medium text-foreground">{{ identityName || 'Sin identidad' }}</p>
                      <p class="truncate text-[11px] text-muted-foreground">@{{ identityName || 'sin-identidad' }} · alias local</p>
                    </div>
                  </div>
                </div>
                <div class="my-1 h-px bg-border"></div>
                <button class="flex w-full items-center gap-2 rounded-md px-3 py-2 text-left text-xs text-muted-foreground hover:bg-muted hover:text-foreground" @click="copyText(repositoryUrl, 'url'); userMenuOpen = false">
                  <Copy class="size-3.5" /> Copiar URL de Chita
                </button>
                <button class="flex w-full items-center gap-2 rounded-md px-3 py-2 text-left text-xs text-muted-foreground hover:bg-muted hover:text-foreground" @click="copyText(repositoryPath, 'path'); userMenuOpen = false">
                  <Code2 class="size-3.5" /> Copiar ruta local
                </button>
                <div class="my-1 h-px bg-border"></div>
                <button class="flex w-full items-center gap-2 rounded-md px-3 py-2 text-left text-xs text-red-200 hover:bg-red-500/10" @click="logout">
                  <LogOut class="size-3.5" /> Cerrar sesión
                </button>
              </div>
            </div>
          </div>
        </div>
        <nav class="flex gap-1 overflow-x-auto px-3 pb-2 lg:hidden">
          <RouterLink
            v-for="item in navigation"
            :key="item.path"
            :to="item.path"
            class="whitespace-nowrap rounded-md px-3 py-1.5 text-xs transition-colors"
            :class="isActive(item.path) ? 'bg-primary/10 text-primary' : 'text-muted-foreground hover:bg-muted'"
          >
            {{ item.label }}
          </RouterLink>
        </nav>
      </header>

      <main class="mx-auto max-w-[1600px] px-4 py-6 sm:px-6 lg:px-8 lg:py-8">
        <div
          v-if="newBranchAlert"
          class="mb-6 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-primary/30 bg-primary/[0.07] px-4 py-3"
          role="status"
          aria-live="polite"
        >
          <div class="min-w-0">
            <p class="text-xs font-semibold text-primary">Nueva rama publicada</p>
            <p class="mt-1 break-words text-xs text-foreground/85">
              Se detectó la rama <span class="font-mono font-medium text-foreground">{{ newBranchAlert.name }}</span>
              <span v-if="newBranchAlert.target" class="text-muted-foreground"> · {{ newBranchAlert.target.slice(0, 12) }}</span>
            </p>
          </div>
          <div class="flex shrink-0 items-center gap-2">
            <Button variant="outline" size="sm" @click="dismissBranchAlert">Descartar</Button>
            <Button size="sm" @click="createPrFromBranch">
              <GitPullRequest class="size-3.5" />
              Create PR
            </Button>
          </div>
        </div>

        <div
          v-if="error || streamError"
          class="mb-6 flex flex-wrap items-center justify-between gap-3 rounded-lg border border-amber-500/30 bg-amber-500/[0.07] px-4 py-3"
          role="alert"
        >
          <div class="min-w-0">
            <p class="text-xs font-semibold text-amber-200">{{ error ? 'No se pudo actualizar' : 'Conexión en vivo interrumpida' }}</p>
            <p class="mt-1 break-words text-xs text-amber-100/80">{{ error ?? streamError }}</p>
          </div>
          <Button variant="outline" size="sm" :disabled="loading" @click="reconnect">
            <RefreshCw class="size-3.5" :class="loading ? 'animate-spin' : ''" />
            Reintentar
          </Button>
        </div>
        <RouterView />
      </main>
    </div>
  </div>
  <ToastHost />
</template>
