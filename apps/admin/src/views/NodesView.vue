<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { Copy, Radio, Shield, SignalHigh, UserPlus, Link2, Share2 } from '@lucide/vue'
import Badge from '@/components/ui/Badge.vue'
import Card from '@/components/ui/Card.vue'
import { fetchJson, postJson } from '@/lib/api'
import { useDashboardStore } from '@/stores/dashboard'

type TrustInfo = { allowed_peers: string[]; local_peer_id: string | null; listen_addr: string | null; invite_url: string | null; peer_aliases?: Record<string, string> }
type PeerRequest = { peer_id: string; first_seen_at: string; last_seen_at: string; connected: boolean; trusted: boolean; dismissed: boolean; alias?: string | null }
type InviteInfo = { token: string; invite_url: string | null; created_at?: string | null; created_by?: string | null; revoked_at?: string | null; consumed_at?: string | null; consumed_by?: string | null; status: string }

const { network } = useDashboardStore()
const connectedPeers = computed(() => network.value?.peers.filter((peer) => peer.connected) ?? [])
const meshState = computed(() => ({
  checking: 'Comprobando',
  not_configured: 'Sin configurar',
  connecting: 'Conectando',
  connected: 'Conectada',
  error: 'Error',
}[network.value?.state ?? 'checking']))
const networkMessage = computed(() => {
  const message = network.value?.message
  if (message === 'a private NetBird listen address is required') return 'Falta configurar la dirección privada de NetBird.'
  if (message === 'No default CHITA identity is configured') return 'No hay una identidad CHITA predeterminada configurada.'
  return message ?? 'Esperando el estado del mesh.'
})

const trust = ref<TrustInfo | null>(null)
const trustError = ref<string | null>(null)
const newPeer = ref('')
const busy = ref(false)
const copied = ref(false)
const peerRequests = ref<PeerRequest[]>([])
const invites = ref<InviteInfo[]>([])
const aliasDraft = ref<Record<string, string>>({})
const lastCreatedInvite = ref<InviteInfo | null>(null)
const invitePage = ref(1)
const invitePageSize = 5
const visibleInvites = computed(() => invites.value.filter((i) => i.status !== 'revoked'))
const invitePageCount = computed(() => Math.max(1, Math.ceil(visibleInvites.value.length / invitePageSize)))
const pagedInvites = computed(() => {
  const start = (invitePage.value - 1) * invitePageSize
  return visibleInvites.value.slice(start, start + invitePageSize)
})

async function loadTrust() {
  try { trust.value = await fetchJson<TrustInfo>('/api/trust') } catch (e) { trustError.value = e instanceof Error ? e.message : String(e) }
}
async function loadPeerRequests() {
  try { peerRequests.value = await fetchJson<PeerRequest[]>('/api/peer-requests') } catch { /* noop */ }
}
async function approvePeer(peer_id: string) {
  busy.value = true
  try { peerRequests.value = await postJson<PeerRequest[]>('/api/peer-requests/approve', { peer_id }); await loadTrust() } catch (e) { trustError.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}
async function dismissPeer(peer_id: string) {
  busy.value = true
  try { peerRequests.value = await postJson<PeerRequest[]>('/api/peer-requests/dismiss', { peer_id }) } catch (e) { trustError.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}
async function loadInvites() {
  try { invites.value = await fetchJson<InviteInfo[]>('/api/invites') } catch { /* noop */ }
}
async function createInvite() {
  busy.value = true
  try {
    lastCreatedInvite.value = await postJson<InviteInfo>('/api/invites', {})
    await loadInvites()
  } catch (e) { trustError.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

async function copyText(value: string) {
  try { await navigator.clipboard.writeText(value) } catch { /* noop */ }
}
async function shareInvite(url: string) {
  if (navigator.share) {
    try { await navigator.share({ title: 'Invitación Chita', text: 'Únete a mi nodo Chita', url }); return } catch { /* fallback */ }
  }
  await copyText(url)
}
async function revokeInvite(token: string) {
  busy.value = true
  try { invites.value = await postJson<InviteInfo[]>('/api/invites/revoke', { token }) } catch (e) { trustError.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

function formatDate(value: string) {
  const d = new Date(value)
  return Number.isNaN(d.getTime()) ? value : d.toLocaleString()
}
async function addPeer() {
  const peer_id = newPeer.value.trim()
  if (!peer_id) return
  busy.value = true
  try { trust.value = await postJson<TrustInfo>('/api/trust', { peer_id }); newPeer.value = '' } catch (e) { trustError.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}
async function removePeer(peer_id: string) {
  busy.value = true
  try { trust.value = await postJson<TrustInfo>('/api/trust/remove', { peer_id }) } catch (e) { trustError.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}
async function copyInvite() {
  if (!trust.value?.invite_url) return
  try { await navigator.clipboard.writeText(trust.value.invite_url) } catch { /* noop */ }
  copied.value = true
  window.setTimeout(() => (copied.value = false), 1500)
}

function aliasFor(peerId: string): string | null {
  return trust.value?.peer_aliases?.[peerId] || peerRequests.value.find(p => p.peer_id === peerId)?.alias || (network.value?.peers.find(p => p.peer_id === peerId) as any)?.alias || null
}
function shortPeer(id: string) { return id.length > 18 ? id.slice(0, 10) + '…' + id.slice(-6) : id }
async function saveAlias(peer_id: string) {
  busy.value = true
  try {
    const alias = (aliasDraft.value[peer_id] || '').trim()
    trust.value = await postJson<TrustInfo>('/api/trust/alias', { peer_id, alias: alias || null })
    aliasDraft.value[peer_id] = alias
    await loadPeerRequests()
  } catch (e) { trustError.value = e instanceof Error ? e.message : String(e) } finally { busy.value = false }
}

onMounted(async () => { await loadTrust(); await loadPeerRequests(); await loadInvites() })
</script>

<template>
  <div class="space-y-6">
    <div>
      <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">NetBird · red privada</p>
      <h1 class="text-2xl font-semibold tracking-tight">Nodos conectados</h1>
      <p class="mt-1 text-sm text-muted-foreground">Solo aparecen peers observados por la red en vivo.</p>
    </div>
    <div class="grid gap-3 sm:grid-cols-3">
      <Card class="p-5">
        <p class="text-xs text-muted-foreground">Estado de la red</p>
        <div class="mt-3 flex items-center gap-2">
          <span class="size-2 rounded-full" :class="network?.state === 'connected' ? 'bg-primary' : network?.state === 'error' ? 'bg-red-400' : 'bg-amber-300'" />
          <span class="text-lg font-semibold">{{ meshState }}</span>
        </div>
      </Card>
      <Card class="p-5">
        <p class="text-xs text-muted-foreground">Peers conectados</p>
        <p class="mt-3 text-3xl font-semibold tabular-nums">{{ connectedPeers.length }}</p>
      </Card>
      <Card class="p-5">
        <p class="text-xs text-muted-foreground">Peer local</p>
        <p class="mt-3 text-lg font-semibold text-foreground">{{ (network?.local_peer_id && aliasFor(network.local_peer_id)) || (trust?.local_peer_id && aliasFor(trust.local_peer_id)) || 'Sin alias' }}</p>
        <p class="mt-1 break-all font-mono text-[11px] text-muted-foreground">{{ network?.local_peer_id ?? trust?.local_peer_id ?? 'No disponible' }}</p>
      </Card>
    </div>
    <div v-if="network?.state === 'error'" class="rounded-md border border-red-500/30 bg-red-500/[0.07] px-4 py-3 text-sm text-red-200" role="alert">
      {{ network.message }}
    </div>

    <Card class="overflow-hidden">
      <div class="flex items-center justify-between gap-3 border-b border-border px-5 py-4">
        <div>
          <h2 class="text-sm font-semibold flex items-center gap-2"><Shield class="size-4 text-primary" /> Invitación y confianza</h2>
          <p class="mt-1 text-xs text-muted-foreground">Genera una invitación one-time, compártela y controla qué peers quedan en la allowlist.</p>
        </div>
        <div class="flex items-center gap-2">
          <button class="rounded-md border border-border bg-muted px-3 py-2 text-xs hover:bg-accent" @click="loadInvites(); loadTrust()">Actualizar</button>
          <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-xs font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy" @click="createInvite"><Link2 class="size-3.5" /> Generar invitación</button>
        </div>
      </div>

      <div class="space-y-6 px-5 py-5">
        <p v-if="trustError" class="rounded-md border border-red-500/30 bg-red-500/[0.07] px-3 py-2 text-xs text-red-200">{{ trustError }}</p>

        <div class="rounded-lg border border-primary/20 bg-primary/[0.04] p-4">
          <p class="text-xs font-semibold text-foreground">Invitación one-time (link completo)</p>
          <p class="mt-1 text-[11px] text-muted-foreground">Se consume al primer uso. Al validarse, el peer queda autorizado.</p>
          <div v-if="lastCreatedInvite?.invite_url" class="mt-3 flex flex-wrap items-center gap-2">
            <code class="block min-w-0 flex-1 overflow-x-auto rounded-md border border-border bg-[#0f1413] px-3 py-2 text-[11px] text-foreground/90">{{ lastCreatedInvite.invite_url }}</code>
            <button class="inline-flex items-center gap-2 rounded-md border border-border bg-muted px-3 py-2 text-xs hover:bg-accent" @click="copyText(lastCreatedInvite.invite_url!)"><Copy class="size-3.5" /> Copiar link</button>
            <button class="inline-flex items-center gap-2 rounded-md border border-border bg-muted px-3 py-2 text-xs hover:bg-accent" @click="shareInvite(lastCreatedInvite.invite_url!)"><Share2 class="size-3.5" /> Compartir</button>
          </div>
          <p v-else class="mt-3 text-xs text-muted-foreground">Genera una invitación para obtener la URL completa con token.</p>
        </div>

        <div>
          <p class="text-xs font-medium text-muted-foreground">URL base del nodo (sin token)</p>
          <div class="mt-2 flex items-center gap-2">
            <code class="block flex-1 overflow-x-auto rounded-md border border-border bg-[#0f1413] px-3 py-2 text-[11px] text-foreground/90">{{ trust?.invite_url ?? 'Configura listen_addr (chita network setup) y recarga' }}</code>
            <button class="inline-flex items-center gap-2 rounded-md border border-border bg-muted px-3 py-2 text-xs hover:bg-accent" :disabled="!trust?.invite_url" @click="copyInvite"><Copy class="size-3.5" /> {{ copied ? 'Copiado' : 'Copiar' }}</button>
          </div>
        </div>

        <div class="grid gap-6 lg:grid-cols-2">
          <div>
            <div class="flex items-center justify-between gap-2">
              <p class="text-xs font-medium text-muted-foreground">Tokens generados</p>
              <span class="text-[11px] text-muted-foreground">{{ visibleInvites.length }}</span>
            </div>
            <div v-if="pagedInvites.length" class="mt-3 divide-y divide-border rounded-md border border-border">
              <div v-for="inv in pagedInvites" :key="inv.token" class="px-3 py-3 space-y-2">
                <div class="flex flex-wrap items-center justify-between gap-2">
                  <div class="flex flex-wrap items-center gap-2">
                    <p class="font-mono text-[11px] font-medium text-foreground">{{ inv.token.slice(0, 10) }}...{{ inv.token.slice(-6) }}</p>
                    <Badge :variant="inv.status === 'pending' ? 'warning' : inv.status === 'consumed' ? 'success' : 'muted'">
                      {{ inv.status === 'pending' ? 'Pendiente' : inv.status === 'consumed' ? 'Consumido' : 'Revocado' }}
                    </Badge>
                  </div>
                  <div class="flex items-center gap-2">
                    <button v-if="inv.invite_url" class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2 py-1 text-[11px] hover:bg-accent" @click="copyText(inv.invite_url!)"><Copy class="size-3" /> Copiar</button>
                    <button v-if="inv.invite_url && inv.status === 'pending'" class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2 py-1 text-[11px] hover:bg-accent" @click="shareInvite(inv.invite_url!)"><Share2 class="size-3" /> Compartir</button>
                    <button v-if="inv.status === 'pending'" class="rounded-md border border-red-400/30 bg-red-400/10 px-2 py-1 text-[11px] text-red-300 hover:bg-red-400/20 disabled:opacity-50" :disabled="busy" @click="revokeInvite(inv.token)">Revocar</button>
                  </div>
                </div>
                <div v-if="inv.invite_url" class="flex items-center gap-2">
                  <code class="block min-w-0 flex-1 overflow-x-auto rounded-md border border-border bg-[#0f1413] px-2.5 py-2 text-[11px] text-foreground/90">{{ inv.invite_url }}</code>
                </div>
                <p class="text-[11px] text-muted-foreground">
                  <span v-if="inv.created_by">por {{ inv.created_by }}</span><span v-else>creador -</span>
                  <span v-if="inv.created_at"> · {{ formatDate(inv.created_at) }}</span>
                  <span v-if="inv.consumed_at"> · consumido {{ inv.consumed_by ? `por ${inv.consumed_by}` : '' }} {{ formatDate(inv.consumed_at) }}</span>
                </p>
              </div>
            </div>
            <div v-if="invitePageCount > 1" class="mt-2 flex items-center justify-between gap-2 text-[11px] text-muted-foreground">
              <span>Página {{ invitePage }} / {{ invitePageCount }}</span>
              <div class="flex items-center gap-2">
                <button class="rounded-md border border-border bg-muted px-2 py-1 hover:bg-accent disabled:opacity-50" :disabled="invitePage <= 1" @click="invitePage = Math.max(1, invitePage - 1)">Anterior</button>
                <button class="rounded-md border border-border bg-muted px-2 py-1 hover:bg-accent disabled:opacity-50" :disabled="invitePage >= invitePageCount" @click="invitePage = Math.min(invitePageCount, invitePage + 1)">Siguiente</button>
              </div>
            </div>
            <div v-if="!pagedInvites.length" class="mt-3 rounded-md border border-dashed border-border px-4 py-6 text-center">
              <p class="text-sm font-medium text-foreground">Sin invitaciones</p>
              <p class="mt-1 text-xs text-muted-foreground">Genera una invitación one-time para compartir el link completo.</p>
            </div>
          </div>

          <div>
            <p class="text-xs font-medium text-muted-foreground">Peers confiables (allowlist)</p>
            <p class="mt-1 text-[11px] text-muted-foreground">Lista vacía = modo abierto. Agrega PeerIds para restringir.</p>
            <div class="mt-3 flex gap-2">
              <input v-model="newPeer" type="text" class="w-full rounded-lg border border-border bg-[#0f1413] px-3 py-2 text-sm text-foreground outline-none ring-primary/30 focus:ring-2" placeholder="12D3KooW..." />
              <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy || !newPeer.trim()" @click="addPeer"><UserPlus class="size-4" /> Agregar</button>
            </div>
            <div v-if="trust?.allowed_peers?.length" class="mt-3 divide-y divide-border rounded-md border border-border">
              <div v-for="p in trust.allowed_peers" :key="p" class="flex flex-wrap items-center gap-3 px-3 py-3">
                <div class="min-w-0 flex-1">
                  <p class="text-sm font-medium text-foreground">{{ aliasFor(p) || shortPeer(p) }}</p>
                  <p class="break-all font-mono text-[11px] text-muted-foreground">{{ p }}</p>
                </div>
                <div class="flex items-center gap-2">
                  <input :value="aliasDraft[p] ?? (trust?.peer_aliases?.[p] || '')" @input="aliasDraft[p] = ($event.target as HTMLInputElement).value" type="text" class="w-36 rounded-md border border-border bg-[#0f1413] px-2 py-1.5 text-xs text-foreground outline-none" placeholder="alias/nick" />
                  <button class="rounded-md border border-border bg-muted px-2 py-1.5 text-xs hover:bg-accent disabled:opacity-50" :disabled="busy" @click="saveAlias(p)">Guardar alias</button>
                  <button class="rounded-md border border-border bg-muted px-2 py-1.5 text-xs hover:bg-accent disabled:opacity-50" :disabled="busy" @click="removePeer(p)">Quitar</button>
                </div>
              </div>
            </div>
            <div v-else class="mt-3 rounded-md border border-dashed border-border px-4 py-6 text-center">
              <p class="text-sm font-medium text-foreground">Sin peers confiables</p>
              <p class="mt-1 text-xs text-muted-foreground">Modo abierto: cualquiera puede sincronizar. Agrega un PeerId para restringir.</p>
            </div>
          </div>
        </div>
      </div>
    </Card>

    <div class="grid gap-6 xl:grid-cols-2">
    <Card class="overflow-hidden">
      <div class="flex items-center justify-between gap-3 border-b border-border px-5 py-4">
        <div>
          <h2 class="text-sm font-semibold">Solicitudes / peers vistos</h2>
          <p class="mt-1 text-xs text-muted-foreground">Peers observados por el mesh. Aprueba para agregarlos a la allowlist.</p>
        </div>
        <button class="rounded-md border border-border bg-muted px-3 py-2 text-xs hover:bg-accent" @click="loadPeerRequests">Actualizar</button>
      </div>
      <div v-if="peerRequests.length" class="divide-y divide-border">
                <div v-for="p in peerRequests" :key="p.peer_id" class="flex flex-wrap items-center gap-3 px-5 py-4">
          <div class="min-w-0 flex-1">
            <p class="text-sm font-medium text-foreground">{{ p.alias || aliasFor(p.peer_id) || shortPeer(p.peer_id) }}</p>
            <p class="break-all font-mono text-[11px] text-muted-foreground">{{ p.peer_id }}</p>
            <p class="mt-1 text-[11px] text-muted-foreground">visto: {{ formatDate(p.last_seen_at) }} · {{ p.connected ? 'conectado' : 'desconectado' }}</p>
          </div>
          <Badge :variant="p.trusted ? 'success' : p.dismissed ? 'muted' : 'warning'">{{ p.trusted ? 'Confiado' : p.dismissed ? 'Descartado' : 'Pendiente' }}</Badge>
          <button v-if="!p.trusted" class="rounded-md border border-primary/40 bg-primary/10 px-2.5 py-1.5 text-xs font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy" @click="approvePeer(p.peer_id)">Aprobar</button>
          <button v-if="!p.dismissed && !p.trusted" class="rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs hover:bg-accent disabled:opacity-50" :disabled="busy" @click="dismissPeer(p.peer_id)">Descartar</button>
        </div>
      </div>
      <div v-else class="px-5 py-8 text-sm text-muted-foreground">No hay peers vistos todavía.</div>
    </Card>

    </div>
    <Card class="overflow-hidden">
      <div class="border-b border-border px-5 py-4">
        <h2 class="text-sm font-semibold">Peers observados</h2>
        <p class="mt-1 text-xs text-muted-foreground">{{ networkMessage }}</p>
      </div>
      <div v-if="connectedPeers.length" class="divide-y divide-border">
        <div v-for="peer in connectedPeers" :key="peer.peer_id" class="flex flex-wrap items-center gap-3 px-5 py-4">
          <div class="grid size-9 place-items-center rounded-full border border-primary/20 bg-primary/10 text-primary">
            <SignalHigh class="size-4" />
          </div>
          <div class="min-w-0 flex-1">
            <p class="text-sm font-medium text-foreground">{{ (peer as any).alias || aliasFor(peer.peer_id) || shortPeer(peer.peer_id) }}</p>
            <p class="break-all font-mono text-[11px] text-muted-foreground">{{ peer.peer_id }}</p>
            <p class="mt-1 text-xs text-muted-foreground">{{ peer.last_error ?? 'Conectado mediante el overlay privado configurado' }}</p>
          </div>
          <Badge variant="success">Conectado</Badge>
          <span v-if="peer.latency_ms !== null" class="text-xs text-muted-foreground">{{ peer.latency_ms }} ms</span>
        </div>
      </div>
      <div v-else class="px-5 py-14 text-center">
        <Radio class="mx-auto size-8 text-muted-foreground" />
        <p class="mt-3 text-sm font-medium">No hay nodos conectados</p>
        <p class="mx-auto mt-1 max-w-md text-xs leading-5 text-muted-foreground">
          {{ networkMessage }}
          Las direcciones configuradas no se muestran como conectadas hasta observar una conexión real.
        </p>
      </div>
    </Card>
  </div>
</template>
