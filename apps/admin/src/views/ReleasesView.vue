<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { Rocket, Plus, Tag, ShieldCheck, BadgeCheck, UserCog, ChevronDown, Search, Check, Loader2 } from '@lucide/vue'
import Card from '@/components/ui/Card.vue'
import Skeleton from '@/components/ui/Skeleton.vue'
import { fetchJson, postJson } from '@/lib/api'
import { toast } from '@/lib/toast'
import { sanitizeHtml } from '@/lib/sanitize'
import RichTextEditor from '@/components/ui/RichTextEditor.vue'

type ReleaseItem = { id: string; name: string; tag: string; body?: string | null; draft?: boolean; prerelease?: boolean; created_at?: string | null; author?: string | null; signed?: boolean | null; verified?: boolean | null }
type Policy = { version:number; director:string; roles: Record<string,string>; updated_at:string }
type IdentityOption = { name: string; public_key_hex?: string | null; fingerprint?: string | null; is_current: boolean }

const loading = ref(true)
const error = ref<string | null>(null)
const releases = ref<ReleaseItem[]>([])
const policy = ref<Policy | null>(null)
const identities = ref<IdentityOption[]>([])
const name = ref('')
const tag = ref('')
const body = ref('')
const draft = ref(false)
const prerelease = ref(false)
const busy = ref(false)
const roleUser = ref('')
const roleValue = ref('signer')

const roleOptions = [
  { value: 'director', label: 'Director' },
  { value: 'release_manager', label: 'Release Manager' },
  { value: 'signer', label: 'Signer' },
  { value: 'maintainer', label: 'Maintainer' },
  { value: 'viewer', label: 'Viewer' },
]
function roleLabel(v: string) {
  return roleOptions.find(o => o.value === v)?.label || v
}
const roleBusy = ref(false)
const identityOpen = ref(false)
const identityQuery = ref('')
const identityPicker = ref<HTMLElement | null>(null)
const actionBusy = ref<Record<string, string>>({})

function onDocClick(e: MouseEvent) {
  const el = identityPicker.value
  if (el && !el.contains(e.target as Node)) identityOpen.value = false
}

const selectedIdentity = computed(() => identities.value.find(i => i.name === roleUser.value) || null)
const filteredIdentities = computed(() => {
  const q = identityQuery.value.trim().toLowerCase()
  const list = identities.value
  if (!q) return list
  return list.filter(i => i.name.toLowerCase().includes(q) || (i.fingerprint || '').toLowerCase().includes(q) || (i.public_key_hex || '').toLowerCase().includes(q))
})

function initials(name: string) {
  const parts = name.trim().split(/[\s._-]+/).filter(Boolean)
  return ((parts[0]?.[0] || '?') + (parts[1]?.[0] || parts[0]?.[1] || '')).toUpperCase()
}
function avatarTone(name: string) {
  const palette = ['bg-emerald-500/20 text-emerald-200 border-emerald-500/30', 'bg-sky-500/20 text-sky-200 border-sky-500/30', 'bg-violet-500/20 text-violet-200 border-violet-500/30', 'bg-amber-500/20 text-amber-200 border-amber-500/30', 'bg-rose-500/20 text-rose-200 border-rose-500/30']
  let h = 0; for (let i=0;i<name.length;i++) h = (h*31 + name.charCodeAt(i)) >>> 0
  return palette[h % palette.length]
}
function shortKey(id: IdentityOption) {
  if (id.fingerprint) return `id:${id.fingerprint}`
  if (id.public_key_hex) return `pk:${id.public_key_hex.slice(0, 12)}…`
  return 'identidad local'
}

async function load() {
  loading.value = true
  error.value = null
  try {
    const [rels, pol, ids] = await Promise.all([
      fetchJson<ReleaseItem[]>('/api/releases'),
      fetchJson<Policy>('/api/policy').catch(()=>null),
      fetchJson<IdentityOption[]>('/api/identities').catch(()=>[]),
    ])
    releases.value = rels
    policy.value = pol
    identities.value = ids
    if (!roleUser.value && ids.length) {
      const current = ids.find(i => i.is_current)
      if (current) roleUser.value = current.name
    }
  }
  catch (e) {
    const msg = e instanceof Error ? e.message : String(e)
    error.value = msg
    toast.error('No se pudieron cargar los releases', msg)
    releases.value = []
  }
  finally { loading.value = false }
}

function selectIdentity(id: IdentityOption) {
  roleUser.value = id.name
  identityQuery.value = ''
  identityOpen.value = false
}

function onIdentityEnter() {
  const q = identityQuery.value.trim()
  if (filteredIdentities.value.length > 0) {
    selectIdentity(filteredIdentities.value[0])
    return
  }
  if (q) {
    roleUser.value = q
    identityQuery.value = ''
    identityOpen.value = false
  }
}

async function createRelease() {
  if (!name.value.trim() || !tag.value.trim() || busy.value) return
  busy.value = true
  try {
    const cleanBody = sanitizeHtml(body.value)
    await postJson('/api/releases', { name: name.value.trim(), tag: tag.value.trim(), body: cleanBody, draft: draft.value, prerelease: prerelease.value })
    toast.success(draft.value ? 'Borrador creado' : 'Release creado', `${name.value.trim()} (${tag.value.trim()})`)
    name.value=''; tag.value=''; body.value=''; draft.value=false; prerelease.value=false
    await load()
  } catch (e) { toast.error('No se pudo crear el release', e instanceof Error ? e.message : String(e)) }
  finally { busy.value = false }
}

async function signRelease(id: string) {
  actionBusy.value[id] = 'sign'
  try { const r:any = await postJson('/api/releases/sign', { id }); toast.success('Release firmado', `Firmante: ${r?.signature?.signer || 'identidad actual'}`); await load() }
  catch(e){ toast.error('No se pudo firmar el release', e instanceof Error ? e.message : String(e)) }
  finally { delete actionBusy.value[id] }
}
async function verifyRelease(id: string) {
  actionBusy.value[id] = 'verify'
  try { const r:any = await postJson('/api/releases/verify', { id }); toast.success('Verificación completada', `${r?.status || (r?.ok ? 'verified' : 'unknown')}${r?.signer ? ` · firmante: ${r.signer}` : ''}`) }
  catch(e){ toast.error('No se pudo verificar el release', e instanceof Error ? e.message : String(e)) }
  finally { delete actionBusy.value[id] }
}
async function publishRelease(id: string) {
  actionBusy.value[id] = 'publish'
  try { await postJson('/api/releases/publish', { id }); toast.success('Release publicado', 'La firma y la política fueron validadas.'); await load() }
  catch(e){ toast.error('No se pudo publicar el release', e instanceof Error ? e.message : String(e)) }
  finally { delete actionBusy.value[id] }
}
async function saveRole() {
  if (!policy.value || !roleUser.value.trim()) return
  roleBusy.value = true
  try {
    const next: Policy = { ...policy.value, roles: { ...(policy.value.roles || {}), [roleUser.value.trim()]: roleValue.value } }
    policy.value = await postJson<Policy>('/api/policy', next)
    toast.success('Rol asignado', `${roleUser.value.trim()} → ${roleLabel(roleValue.value)}`)
  } catch(e){ toast.error('No se pudo asignar el rol', e instanceof Error ? e.message : String(e)) }
  finally { roleBusy.value = false }
}

onMounted(() => {
  void load()
  document.addEventListener('click', onDocClick)
})
onBeforeUnmount(() => document.removeEventListener('click', onDocClick))
</script>

<template>
  <div class="space-y-6">
    <div class="flex flex-wrap items-center justify-between gap-4">
      <p class="text-sm text-muted-foreground">Releases con firma criptográfica y control por roles (P2P/local-first).</p>
      <div class="text-xs text-muted-foreground">{{ releases.length }} release(s)</div>
    </div>


    <div class="grid gap-6 xl:grid-cols-2">
      <Card v-if="loading && !policy" class="p-4 space-y-3">
        <Skeleton class="h-4 w-36" />
        <Skeleton class="h-3 w-56" />
        <Skeleton class="h-9 w-full" />
        <Skeleton class="h-9 w-full" />
        <Skeleton class="h-9 w-2/3" />
      </Card>
      <Card v-else-if="policy" class="p-4">
        <div class="flex items-center gap-2 text-sm"><ShieldCheck class="size-4 text-primary" /><span class="font-medium">Política de roles</span></div>
        <p class="mt-2 text-xs text-muted-foreground">Director: <span class="font-mono text-foreground/80">{{ policy.director || 'sin definir' }}</span></p>
        <div class="mt-3 space-y-1">
          <div v-for="(r, u) in policy.roles" :key="String(u)" class="flex items-center justify-between rounded border border-border bg-muted/30 px-2 py-1.5 text-xs">
            <div class="flex min-w-0 items-center gap-2">
              <span class="grid size-6 shrink-0 place-items-center rounded-full border text-[9px] font-semibold" :class="avatarTone(String(u))">{{ initials(String(u)) }}</span>
              <span class="truncate font-mono text-foreground/85">{{ u }}</span>
            </div>
            <span class="rounded border border-border bg-card px-1.5 py-0.5 text-[10px] text-muted-foreground">{{ roleLabel(String(r)) }}</span>
          </div>
          <p v-if="!policy.roles || !Object.keys(policy.roles).length" class="text-xs text-muted-foreground">Sin roles asignados aún.</p>
        </div>
      </Card>

      <Card class="p-4">
        <div class="flex items-center gap-2 text-sm"><UserCog class="size-4 text-primary" /><span class="font-medium">Asignar rol (Director)</span></div>
        <p class="mt-2 text-xs text-muted-foreground">Controla quién firma/publica. Solo el Director puede guardar.</p>
        <div class="mt-3 grid gap-2 sm:grid-cols-[minmax(0,1fr)_180px_auto]">
          <div ref="identityPicker" class="relative">
            <button type="button" class="flex h-10 w-full items-center gap-3 rounded-md border border-border bg-card px-3 text-left text-xs text-foreground outline-none hover:border-primary/40 focus:ring-2 focus:ring-primary/30" @click="identityOpen = !identityOpen; if (identityOpen) identityQuery = ''">
              <span class="grid size-7 shrink-0 place-items-center rounded-full border text-[10px] font-semibold" :class="avatarTone(selectedIdentity?.name || roleUser || 'x')">{{ initials(selectedIdentity?.name || roleUser || '?') }}</span>
              <span class="min-w-0 flex-1">
                <span class="block truncate font-medium">{{ selectedIdentity?.name || roleUser || 'Seleccionar identidad…' }}</span>
                <span class="block truncate text-[10px] text-muted-foreground">{{ selectedIdentity ? shortKey(selectedIdentity) : 'Nombre + huella de identidad' }}</span>
              </span>
              <ChevronDown class="size-4 shrink-0 text-muted-foreground" />
            </button>

            <div v-if="identityOpen" class="absolute z-30 mt-2 w-full overflow-hidden rounded-lg border border-border bg-[#111615] shadow-2xl">
              <div class="border-b border-border p-2">
                <div class="relative">
                  <Search class="pointer-events-none absolute left-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground" />
                  <input
                    v-model="identityQuery"
                    type="text"
                    placeholder="Buscar identidad o huella..."
                    class="h-8 w-full rounded-md border border-border bg-card pl-8 pr-3 text-xs text-foreground outline-none focus:ring-2 focus:ring-primary/30"
                    @keydown.enter.prevent="onIdentityEnter"
                    @keydown.esc="identityOpen = false"
                  />
                </div>
              </div>
              <div class="max-h-64 overflow-auto p-1">
                <button
                  v-for="id in filteredIdentities"
                  :key="id.name"
                  type="button"
                  class="flex w-full items-center gap-3 rounded-md px-2.5 py-2 text-left hover:bg-muted/60"
                  @click="selectIdentity(id)"
                >
                  <span class="grid size-8 shrink-0 place-items-center rounded-full border text-[10px] font-semibold" :class="avatarTone(id.name)">{{ initials(id.name) }}</span>
                  <span class="min-w-0 flex-1">
                    <span class="flex items-center gap-2">
                      <span class="truncate text-xs font-medium text-foreground">{{ id.name }}</span>
                      <span v-if="id.is_current" class="rounded border border-primary/30 bg-primary/10 px-1.5 py-0.5 text-[9px] text-primary">actual</span>
                    </span>
                    <span class="block truncate font-mono text-[10px] text-muted-foreground">{{ shortKey(id) }}</span>
                  </span>
                  <Check v-if="roleUser === id.name" class="size-4 shrink-0 text-primary" />
                </button>
                <button
                  v-if="!filteredIdentities.length && identityQuery.trim()"
                  type="button"
                  class="flex w-full items-center gap-3 rounded-md px-2.5 py-2 text-left hover:bg-muted/60"
                  @click="onIdentityEnter"
                >
                  <span class="grid size-8 shrink-0 place-items-center rounded-full border bg-muted/40 text-[10px] font-semibold text-foreground/80" :class="avatarTone(identityQuery.trim())">{{ initials(identityQuery.trim()) }}</span>
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-xs font-medium text-foreground">Usar "{{ identityQuery.trim() }}"</span>
                    <span class="block truncate text-[10px] text-muted-foreground">Enter para seleccionar esta identidad manualmente</span>
                  </span>
                </button>
                <div v-else-if="!filteredIdentities.length" class="px-3 py-4 text-xs text-muted-foreground">Escribe un nombre y presiona Enter para usarlo.</div>
              </div>
            </div>
          </div>

          <select v-model="roleValue" class="h-10 rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none focus:ring-2 focus:ring-primary/30">
            <option v-for="opt in roleOptions" :key="opt.value" :value="opt.value">{{ opt.label }}</option>
          </select>
          <button class="inline-flex h-10 items-center justify-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 text-xs font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="roleBusy || !roleUser.trim()" @click="saveRole">
            <Loader2 v-if="roleBusy" class="size-3.5 animate-spin" />
            {{ roleBusy ? 'Guardando…' : 'Guardar rol' }}
          </button>
        </div>
        <p v-if="selectedIdentity?.public_key_hex" class="mt-2 truncate font-mono text-[10px] text-muted-foreground">pk: {{ selectedIdentity.public_key_hex }}</p>
      </Card>
    </div>

    <div class="grid gap-6 xl:grid-cols-[460px_minmax(0,1fr)]">
      <Card class="p-5 space-y-4">
        <div>
          <h2 class="text-sm font-semibold">Nuevo release</h2>
          <p class="mt-1 text-xs text-muted-foreground">Crea draft o release. Para publicar: firma y luego publicar (según rol).</p>
        </div>
        <label class="block text-[11px] font-medium text-muted-foreground"><span class="mb-1.5 block">Título</span>
          <input v-model="name" type="text" placeholder="v0.1.0 - Primera versión" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none focus:ring-2 focus:ring-primary/30" />
        </label>
        <label class="block text-[11px] font-medium text-muted-foreground"><span class="mb-1.5 block">Tag</span>
          <input v-model="tag" type="text" placeholder="v0.1.0" class="h-9 w-full rounded-md border border-border bg-card px-3 text-xs text-foreground outline-none focus:ring-2 focus:ring-primary/30" />
        </label>
        <div class="block text-[11px] font-medium text-muted-foreground">
          <span class="mb-1.5 block">Notas</span>
          <RichTextEditor v-model="body" placeholder="Qué cambió en este release..." />
        </div>
        <div class="flex flex-wrap gap-4 text-xs text-muted-foreground">
          <label class="inline-flex items-center gap-2"><input v-model="draft" type="checkbox" /> Draft (no publicable)</label>
          <label class="inline-flex items-center gap-2"><input v-model="prerelease" type="checkbox" /> Pre-release</label>
        </div>
        <div class="flex justify-end">
          <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy || !name.trim() || !tag.trim()" @click="createRelease">
            <Loader2 v-if="busy" class="size-4 animate-spin" />
            <Plus v-else class="size-4" />
            {{ busy ? (draft ? 'Creando borrador…' : 'Creando release…') : (draft ? 'Crear borrador' : 'Crear release') }}
          </button>
        </div>
      </Card>

      <Card class="overflow-hidden">
        <div class="flex items-center justify-between gap-3 border-b border-border px-5 py-4">
          <div>
            <h2 class="text-sm font-semibold">Línea de tiempo de releases</h2>
            <p class="mt-1 text-xs text-muted-foreground">Historial de publicaciones, firmas y borradores.</p>
          </div>
          <div class="text-xs text-muted-foreground">{{ releases.length }} total</div>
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
                <Skeleton class="h-16 w-full" />
              </div>
            </div>
          </div>
        </div>

        <div v-else-if="!releases.length" class="px-5 py-12 text-center">
          <div class="mx-auto grid size-10 place-items-center rounded-full border border-border bg-muted/40">
            <Rocket class="size-4 text-muted-foreground" />
          </div>
          <p class="mt-3 text-sm font-medium text-foreground">No hay releases todavía</p>
          <p class="mt-1 text-xs text-muted-foreground">Crea el primero para iniciar la línea de tiempo.</p>
        </div>

        <div v-else class="px-5 py-5">
          <div class="relative">
            <div class="absolute bottom-2 left-[13px] top-2 w-px bg-border"></div>
            <div class="space-y-5">
              <article v-for="(r, idx) in releases" :key="r.id" class="relative grid grid-cols-[28px_minmax(0,1fr)] gap-4">
                <div class="relative z-10 flex justify-center">
                  <div class="grid size-7 place-items-center rounded-full border shadow-sm"
                    :class="!r.draft ? 'border-primary/40 bg-primary/15 text-primary' : r.prerelease ? 'border-amber-500/40 bg-amber-500/10 text-amber-200' : 'border-border bg-[#141918] text-muted-foreground'">
                    <Rocket class="size-3.5" />
                  </div>
                </div>

                <div class="min-w-0 rounded-lg border border-border bg-card/60 p-4">
                  <div class="flex flex-wrap items-start justify-between gap-3">
                    <div class="min-w-0">
                      <div class="flex flex-wrap items-center gap-2">
                        <h3 class="text-sm font-semibold text-foreground">{{ r.name }}</h3>
                        <span v-if="r.draft" class="rounded border border-border bg-muted px-1.5 py-0.5 text-[10px] text-muted-foreground">Draft</span>
                        <span v-else class="rounded border border-primary/30 bg-primary/10 px-1.5 py-0.5 text-[10px] text-primary">Publicado</span>
                        <span v-if="r.prerelease" class="rounded border border-amber-500/30 bg-amber-500/10 px-1.5 py-0.5 text-[10px] text-amber-200">Pre-release</span>
                        <span v-if="idx === 0" class="rounded border border-sky-500/30 bg-sky-500/10 px-1.5 py-0.5 text-[10px] text-sky-200">Más reciente</span>
                      </div>

                      <div class="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
                        <span class="inline-flex items-center gap-1.5"><Tag class="size-3.5" /><span class="font-mono text-foreground/85">{{ r.tag }}</span></span>
                        <span v-if="r.author" class="inline-flex items-center gap-1.5">
                          <span class="grid size-4 place-items-center rounded-full border text-[8px] font-semibold" :class="avatarTone(r.author)">{{ initials(r.author) }}</span>
                          <span>{{ r.author }}</span>
                        </span>
                        <span v-if="r.created_at">{{ new Date(r.created_at).toLocaleString() }}</span>
                      </div>
                    </div>
                  </div>

                  <div v-if="r.body" class="release-body mt-3 rounded-md border border-border/70 bg-[#0f1413] px-3 py-2.5 text-sm text-foreground/85" v-html="sanitizeHtml(r.body)"></div>
                  <p v-else class="mt-3 text-xs text-muted-foreground">Sin notas de release.</p>

                  <div class="mt-4 flex flex-wrap items-center justify-between gap-3 border-t border-border/70 pt-3">
                    <div class="flex flex-wrap gap-2">
                      <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs text-foreground hover:bg-accent disabled:opacity-50" :disabled="!!actionBusy[r.id]" @click="signRelease(r.id)">
                        <Loader2 v-if="actionBusy[r.id] === 'sign'" class="size-3.5 animate-spin" /><BadgeCheck v-else class="size-3.5" /> {{ actionBusy[r.id] === 'sign' ? 'Firmando…' : 'Firmar' }}
                      </button>
                      <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs text-foreground hover:bg-accent disabled:opacity-50" :disabled="!!actionBusy[r.id]" @click="verifyRelease(r.id)">
                        <Loader2 v-if="actionBusy[r.id] === 'verify'" class="size-3.5 animate-spin" /><ShieldCheck v-else class="size-3.5" /> {{ actionBusy[r.id] === 'verify' ? 'Verificando…' : 'Verificar' }}
                      </button>
                      <button class="inline-flex items-center gap-1.5 rounded-md border border-primary/30 bg-primary/10 px-2.5 py-1.5 text-xs text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="!!actionBusy[r.id]" @click="publishRelease(r.id)">
                        <Loader2 v-if="actionBusy[r.id] === 'publish'" class="size-3.5 animate-spin" />{{ actionBusy[r.id] === 'publish' ? 'Publicando…' : 'Publicar' }}
                      </button>
                    </div>
                    <div class="text-[11px] text-muted-foreground">
                      {{ r.draft ? 'Borrador (no publicable sin publicar)' : 'Listo para distribución' }}
                    </div>
                  </div>
                </div>
              </article>
            </div>
          </div>
        </div>
      </Card>
    </div>
  </div>
</template>

<style scoped>
.release-body :deep(h3) { font-size: 0.95rem; font-weight: 600; margin: 0.35rem 0; color: #eef3f1; }
.release-body :deep(p) { margin: 0.2rem 0; }
.release-body :deep(ul) { list-style: disc; padding-left: 1.25rem; margin: 0.25rem 0; }
.release-body :deep(ol) { list-style: decimal; padding-left: 1.25rem; margin: 0.25rem 0; }
.release-body :deep(blockquote) { border-left: 2px solid rgba(62,207,142,.4); padding-left: .6rem; color: #a8b3ad; margin: .25rem 0; }
.release-body :deep(a) { color: #3ecf8e; text-decoration: underline; }
</style>
