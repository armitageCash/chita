<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { KeyRound, Save, Shield, Trash2, Variable } from '@lucide/vue'
import Card from '@/components/ui/Card.vue'
import Select from '@/components/ui/Select.vue'
import { fetchJson, postJson } from '@/lib/api'

type SecretsView = { secrets: string[]; vars: Record<string, string> }
type PoliciesView = { protected_branches: string[]; require_approval: boolean; min_approvals: number }

const secretsView = ref<SecretsView>({ secrets: [], vars: {} })
const kind = ref<'secret' | 'var'>('secret')
const name = ref('')
const value = ref('')
const busy = ref(false)
const error = ref<string | null>(null)
const message = ref<string | null>(null)

const tab = ref<'secrets' | 'policies'>('secrets')
const policies = ref<PoliciesView>({ protected_branches: ['main'], require_approval: true, min_approvals: 1 })
const protectedInput = ref('main')

async function load() {
  try {
    const [s, p] = await Promise.all([
      fetchJson<SecretsView>('/api/actions/secrets'),
      fetchJson<PoliciesView>('/api/settings/policies'),
    ])
    secretsView.value = s
    policies.value = p
    protectedInput.value = p.protected_branches.join(', ')
    error.value = null
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  }
}

async function savePolicies() {
  busy.value = true
  message.value = null
  try {
    const protected_branches = protectedInput.value.split(',').map(s => s.trim()).filter(Boolean)
    policies.value = await postJson<PoliciesView>('/api/settings/policies', {
      protected_branches,
      require_approval: policies.value.require_approval,
      min_approvals: Number(policies.value.min_approvals || 1),
    })
    protectedInput.value = policies.value.protected_branches.join(', ')
    error.value = null
    message.value = 'Políticas guardadas.'
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}

async function save() {
  const n = name.value.trim()
  if (!n) return
  busy.value = true
  message.value = null
  try {
    secretsView.value = await postJson<SecretsView>('/api/actions/secrets', { kind: kind.value, name: n, value: value.value })
    name.value = ''
    value.value = ''
    error.value = null
    message.value = kind.value === 'secret' ? 'Secreto guardado.' : 'Variable guardada.'
  } catch (e) {
    error.value = e instanceof Error ? e.message : String(e)
  } finally {
    busy.value = false
  }
}

async function remove(kindToDelete: 'secret' | 'var', key: string) {
  busy.value = true
  message.value = null
  try {
    secretsView.value = await postJson<SecretsView>('/api/actions/secrets/delete', { kind: kindToDelete, name: key })
    error.value = null
    message.value = 'Eliminado.'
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
    <div>
      <p class="mb-1 text-[10px] font-semibold uppercase tracking-[0.16em] text-primary">Administración</p>
      <h1 class="text-2xl font-semibold tracking-tight">Configuración</h1>
      <p class="mt-1 text-sm text-muted-foreground">Gestiona secretos/variables de Actions y políticas de merge/protección de ramas.</p>
    </div>

    <div class="flex gap-2 border-b border-border">
      <button class="px-3 py-2 text-sm font-medium" :class="tab==='secrets' ? 'border-b-2 border-primary text-foreground' : 'text-muted-foreground hover:text-foreground'" @click="tab='secrets'">Secretos y variables</button>
      <button class="px-3 py-2 text-sm font-medium" :class="tab==='policies' ? 'border-b-2 border-primary text-foreground' : 'text-muted-foreground hover:text-foreground'" @click="tab='policies'">Políticas de merge</button>
    </div>

    <p v-if="error" class="rounded-md border border-red-400/20 bg-red-400/10 px-4 py-3 text-sm text-red-300">{{ error }}</p>
    <p v-if="message" class="rounded-md border border-primary/20 bg-primary/10 px-4 py-3 text-sm text-primary">{{ message }}</p>

    <div v-if="tab==='secrets'" class="grid gap-6 xl:grid-cols-[420px_minmax(0,1fr)]">
      <Card class="overflow-hidden">
        <div class="border-b border-border px-5 py-4">
          <h2 class="text-sm font-semibold flex items-center gap-2"><KeyRound class="size-4 text-primary" /> Agregar / actualizar</h2>
          <p class="mt-1 text-xs text-muted-foreground">Usa secretos para tokens. Usa variables para valores no sensibles.</p>
        </div>
        <div class="space-y-4 px-5 py-5">
          <div class="flex gap-2">
            <Select
              :model-value="kind"
              :options="[{label:'Secreto', value:'secret'}, {label:'Variable', value:'var'}]"
              class="w-40 shrink-0"
              @update:model-value="(v) => kind = (v as 'secret'|'var')"
            />
            <input v-model="name" type="text" placeholder="NOMBRE (ej. DEPLOY_TOKEN)" class="min-w-0 flex-1 rounded-md border border-border bg-[#0f1413] px-3 py-2 text-sm text-foreground outline-none" />
          </div>
          <input v-model="value" :type="kind === 'secret' ? 'password' : 'text'" :placeholder="kind === 'secret' ? 'Valor secreto (oculto)' : 'Valor'" class="w-full rounded-md border border-border bg-[#0f1413] px-3 py-2 text-sm text-foreground outline-none" />
          <p class="text-[11px] text-muted-foreground">
            {{ kind === 'secret' ? 'Se guarda localmente en .chita/actions/secrets.toml y se inyecta como env al job. Nunca se muestra el valor.' : 'Las variables también se inyectan como env al job y pueden verse aquí.' }}
          </p>
          <div class="flex justify-end">
            <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy || !name.trim()" @click="save">
              <Save class="size-4" /> Guardar
            </button>
          </div>
        </div>
      </Card>

      <div class="space-y-6">
        <Card class="overflow-hidden">
          <div class="border-b border-border px-5 py-4 flex items-center gap-2">
            <Shield class="size-4 text-primary" />
            <div>
              <h2 class="text-sm font-semibold">Secretos</h2>
              <p class="mt-1 text-xs text-muted-foreground">Solo se muestran nombres. Valores enmascarados en logs.</p>
            </div>
          </div>
          <div v-if="secretsView.secrets.length" class="divide-y divide-border">
            <div v-for="s in secretsView.secrets" :key="s" class="flex items-center justify-between gap-3 px-5 py-3">
              <div class="flex items-center gap-3 min-w-0">
                <KeyRound class="size-4 text-muted-foreground shrink-0" />
                <span class="font-mono text-sm text-foreground truncate">{{ s }}</span>
                <span class="text-[11px] text-muted-foreground">••••••</span>
              </div>
              <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs text-muted-foreground hover:text-red-300 disabled:opacity-50" :disabled="busy" @click="remove('secret', s)">
                <Trash2 class="size-3.5" /> Eliminar
              </button>
            </div>
          </div>
          <div v-else class="px-5 py-8 text-sm text-muted-foreground">No hay secretos configurados.</div>
        </Card>

        <Card class="overflow-hidden">
          <div class="border-b border-border px-5 py-4 flex items-center gap-2">
            <Variable class="size-4 text-primary" />
            <div>
              <h2 class="text-sm font-semibold">Variables (environments / vars)</h2>
              <p class="mt-1 text-xs text-muted-foreground">Variables no sensibles disponibles para workflows.</p>
            </div>
          </div>
          <div v-if="Object.keys(secretsView.vars).length" class="divide-y divide-border">
            <div v-for="(val, key) in secretsView.vars" :key="String(key)" class="flex items-center justify-between gap-3 px-5 py-3">
              <div class="min-w-0">
                <p class="font-mono text-sm text-foreground">{{ key }}</p>
                <p class="truncate text-xs text-muted-foreground">{{ val }}</p>
              </div>
              <button class="inline-flex items-center gap-1.5 rounded-md border border-border bg-muted px-2.5 py-1.5 text-xs text-muted-foreground hover:text-red-300 disabled:opacity-50" :disabled="busy" @click="remove('var', String(key))">
                <Trash2 class="size-3.5" /> Eliminar
              </button>
            </div>
          </div>
          <div v-else class="px-5 py-8 text-sm text-muted-foreground">No hay variables configuradas.</div>
        </Card>
      </div>
    </div>

    <div v-if="tab==='policies'" class="grid gap-6 xl:grid-cols-[520px_minmax(0,1fr)]">
      <Card class="overflow-hidden">
        <div class="border-b border-border px-5 py-4">
          <h2 class="text-sm font-semibold">Protección de ramas y merge</h2>
          <p class="mt-1 text-xs text-muted-foreground">Define reglas antes de mezclar. Aplica a ramas protegidas (ej. main).</p>
        </div>
        <div class="space-y-4 px-5 py-5">
          <label class="block">
            <span class="mb-1.5 block text-xs font-medium text-muted-foreground">Ramas protegidas (coma-separadas)</span>
            <input v-model="protectedInput" type="text" class="w-full rounded-md border border-border bg-[#0f1413] px-3 py-2 text-sm text-foreground outline-none" placeholder="main, develop" />
          </label>
          <label class="flex items-center gap-3 text-sm text-foreground">
            <input type="checkbox" v-model="policies.require_approval" class="rounded border-border" />
            Requerir aprobación antes de mezclar
          </label>
          <label class="block">
            <span class="mb-1.5 block text-xs font-medium text-muted-foreground">Mínimo de aprobaciones</span>
            <input v-model.number="policies.min_approvals" type="number" min="1" class="w-32 rounded-md border border-border bg-[#0f1413] px-3 py-2 text-sm text-foreground outline-none" />
          </label>
          <div class="flex justify-end">
            <button class="inline-flex items-center gap-2 rounded-md border border-primary/40 bg-primary/10 px-3 py-2 text-sm font-medium text-primary hover:bg-primary/20 disabled:opacity-50" :disabled="busy" @click="savePolicies">
              <Save class="size-4" /> Guardar políticas
            </button>
          </div>
        </div>
      </Card>

      <Card class="p-5 space-y-4">
        <div>
          <h2 class="text-sm font-semibold">Política actual (guardada)</h2>
          <p class="mt-1 text-xs text-muted-foreground">Esto es lo que el backend tiene configurado ahora.</p>
        </div>
        <div class="space-y-3">
          <div>
            <p class="text-xs text-muted-foreground">Ramas protegidas</p>
            <div class="mt-2 flex flex-wrap gap-2">
              <span v-for="b in policies.protected_branches" :key="b" class="inline-flex items-center rounded-md border border-primary/20 bg-primary/10 px-2 py-1 text-[11px] text-primary">{{ b }}</span>
              <span v-if="!policies.protected_branches.length" class="text-sm text-muted-foreground">Ninguna</span>
            </div>
          </div>
          <div class="text-sm text-foreground">
            <p>Requerir aprobación: <span class="font-medium" :class="policies.require_approval ? 'text-primary' : 'text-muted-foreground'">{{ policies.require_approval ? 'Sí' : 'No' }}</span></p>
            <p class="mt-1">Mínimo de aprobaciones: <span class="font-medium">{{ policies.min_approvals }}</span></p>
          </div>
        </div>
        <div class="border-t border-border pt-4">
          <h3 class="text-sm font-semibold">Cómo funciona</h3>
          <ul class="mt-2 space-y-2 text-sm text-muted-foreground list-disc pl-5">
            <li>Si la rama destino está protegida y “Requerir aprobación” está activo, el merge se bloquea hasta tener el mínimo de aprobaciones.</li>
            <li>Las políticas se guardan en <span class="font-mono text-foreground/80">.chita/config.toml</span>.</li>
          </ul>
        </div>
      </Card>
    </div>
  </div>
</template>
