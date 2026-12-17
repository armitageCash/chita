<script setup lang="ts">
import { computed, ref, onMounted } from 'vue'
import { Bold, Code, Eye, Italic, Link2, List, ListOrdered, PenLine, Quote, Heading2 } from '@lucide/vue'
import { cn } from '@/lib/utils'
import { fetchJson } from '@/lib/api'

const props = withDefaults(defineProps<{
  modelValue: string
  placeholder?: string
  rows?: number
  disabled?: boolean
  class?: string
}>(), {
  placeholder: 'Escribe en Markdown…',
  rows: 6,
  disabled: false,
})

const emit = defineEmits<{ 'update:modelValue': [value: string] }>()
const mode = ref<'write' | 'preview'>('write')
const area = ref<HTMLTextAreaElement | null>(null)
const mentionOpen = ref(false)
const mentionQuery = ref('')
const mentionIndex = ref(0)
const mentionStart = ref<number | null>(null)
const identityNames = ref<string[]>([])
let identitiesLoaded = false

async function ensureIdentities() {
  if (identitiesLoaded) return
  identitiesLoaded = true
  const names = new Set<string>(identityNames.value)

  // Fast path: session identity (local, no keystore decrypt)
  try {
    const me = await fetchJson<{ identity_name?: string; name?: string }>('/api/session')
    const n = String((me as any)?.identity_name || (me as any)?.name || '').trim()
    if (n) names.add(n)
  } catch {}
  if (names.size > 0) identityNames.value = Array.from(names)

  // Background enrichment (light: no key decrypt)
  void (async () => {
    try {
      const rows = await fetchJson<Array<{ identity_name?: string; name?: string }>>('/api/identities?light=1')
      for (const r of rows || []) {
        const n = String(r.identity_name || r.name || '').trim()
        if (n) names.add(n)
      }
      identityNames.value = Array.from(names)
    } catch {}
  })()

  if (identityNames.value.length === 0) identitiesLoaded = false
}

onMounted(() => { void ensureIdentities() })

const mentionSuggestions = computed(() => {
  const q = mentionQuery.value.trim().toLowerCase()
  const base = identityNames.value
  const list = q ? base.filter(n => n.toLowerCase().includes(q)) : base
  return list.slice(0, 6)
})

function update(v: string) { emit('update:modelValue', v) }

function refreshMentionState() {
  const el = area.value
  if (!el) { mentionOpen.value = false; return }
  const pos = el.selectionStart ?? 0
  const value = props.modelValue ?? ''
  const before = value.slice(0, pos)
  const m = before.match(/(^|\s)@([\w.-]*)$/)
  if (!m) { mentionOpen.value = false; mentionQuery.value = ''; mentionStart.value = null; return }
  mentionQuery.value = m[2] || ''
  mentionStart.value = pos - (m[2] || '').length - 1
  mentionIndex.value = 0
  mentionOpen.value = true
  if (!identitiesLoaded) void ensureIdentities()
}

function onInput(e: Event) {
  update((e.target as HTMLTextAreaElement).value)
  requestAnimationFrame(refreshMentionState)
}

function applyMention(name: string) {
  const el = area.value
  const value = props.modelValue ?? ''
  const start = mentionStart.value
  const pos = el?.selectionStart ?? value.length
  if (start == null) return
  const next = value.slice(0, start) + '@' + name + ' ' + value.slice(pos)
  update(next)
  mentionOpen.value = false
  mentionQuery.value = ''
  mentionStart.value = null
  requestAnimationFrame(() => {
    if (!el) return
    const c = start + name.length + 2
    el.focus()
    el.setSelectionRange(c, c)
  })
}

function onKeydown(e: KeyboardEvent) {
  if (!mentionOpen.value || mentionSuggestions.value.length === 0) return
  if (e.key === 'ArrowDown') { e.preventDefault(); mentionIndex.value = (mentionIndex.value + 1) % mentionSuggestions.value.length }
  else if (e.key === 'ArrowUp') { e.preventDefault(); mentionIndex.value = (mentionIndex.value - 1 + mentionSuggestions.value.length) % mentionSuggestions.value.length }
  else if (e.key === 'Enter' || e.key === 'Tab') { e.preventDefault(); const name = mentionSuggestions.value[mentionIndex.value]; if (name) applyMention(name) }
  else if (e.key === 'Escape') { mentionOpen.value = false }
}

function wrap(before: string, after = before, sample = '') {
  const el = area.value
  if (!el) return
  const start = el.selectionStart ?? 0
  const end = el.selectionEnd ?? 0
  const value = props.modelValue ?? ''
  const selected = value.slice(start, end) || sample
  const next = value.slice(0, start) + before + selected + after + value.slice(end)
  update(next)
  requestAnimationFrame(() => {
    el.focus()
    const cursor = start + before.length + selected.length
    el.setSelectionRange(cursor, cursor)
  })
}

function prefix(linePrefix: string) {
  const el = area.value
  if (!el) return
  const start = el.selectionStart ?? 0
  const value = props.modelValue ?? ''
  const lineStart = value.lastIndexOf('\n', start - 1) + 1
  const next = value.slice(0, lineStart) + linePrefix + value.slice(lineStart)
  update(next)
  requestAnimationFrame(() => {
    el.focus()
    const pos = start + linePrefix.length
    el.setSelectionRange(pos, pos)
  })
}

function insertLink() {
  const el = area.value
  const start = el?.selectionStart ?? 0
  const end = el?.selectionEnd ?? 0
  const value = props.modelValue ?? ''
  const selected = value.slice(start, end) || 'texto'
  const next = value.slice(0, start) + `[${selected}](url)` + value.slice(end)
  update(next)
  requestAnimationFrame(() => { el?.focus() })
}

function escapeHtml(s: string) {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}

const rendered = computed(() => {
  const src = props.modelValue || ''
  if (!src.trim()) return '<p class="text-muted-foreground">Nada para previsualizar.</p>'
  // code fences
  let html = escapeHtml(src)
  html = html.replace(/```([\s\S]*?)```/g, (_m, code) => `<pre class="my-3 overflow-x-auto rounded-md border border-border bg-[#0a0f0e] p-3 text-[12px]"><code>${code.replace(/^\n|\n$/g,'')}</code></pre>`)
  html = html.replace(/`([^`\n]+)`/g, '<code class="rounded bg-[#0a0f0e] px-1.5 py-0.5 text-[12px] text-primary">$1</code>')
  html = html.replace(/^### (.+)$/gm, '<h3 class="mt-3 mb-1 text-sm font-semibold text-foreground">$1</h3>')
  html = html.replace(/^## (.+)$/gm, '<h2 class="mt-4 mb-1 text-base font-semibold text-foreground">$1</h2>')
  html = html.replace(/^# (.+)$/gm, '<h1 class="mt-4 mb-2 text-lg font-semibold text-foreground">$1</h1>')
  html = html.replace(/^&gt; (.+)$/gm, '<blockquote class="my-2 border-l-2 border-primary/40 pl-3 text-muted-foreground">$1</blockquote>')
  html = html.replace(/^\- (.+)$/gm, '<li class="ml-4 list-disc">$1</li>')
  html = html.replace(/^\d+\. (.+)$/gm, '<li class="ml-4 list-decimal">$1</li>')
  html = html.replace(/\*\*(.+?)\*\*/g, '<strong class="font-semibold text-foreground">$1</strong>')
  html = html.replace(/\*(.+?)\*/g, '<em>$1</em>')
  html = html.replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<a class="text-primary underline underline-offset-2" href="$2" target="_blank" rel="noreferrer">$1</a>')
  html = html.replace(/(^|[\s(>])@([A-Za-z0-9_.-]+)/g, '$1<span class="rounded bg-primary/15 px-1 py-0.5 font-medium text-primary">@$2</span>')
  // paragraphs
  html = html.split(/\n{2,}/).map(block => {
    if (/^<(h\d|pre|blockquote|li)/.test(block.trim())) return block
    return `<p class="my-2 leading-relaxed">${block.replace(/\n/g,'<br/>')}</p>`
  }).join('\n')
  // wrap loose li
  html = html.replace(/(<li[\s\S]*?<\/li>)(?!\s*<li)/g, (m) => m)
  return html
})
</script>

<template>
  <div :class="cn('rounded-lg border border-border bg-[#0f1413] ring-primary/30 focus-within:ring-2', props.class)">
    <div class="flex flex-wrap items-center justify-between gap-2 border-b border-border bg-[#0c1110] px-2 py-1.5">
      <div class="flex items-center gap-1">
        <button type="button" class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 text-xs transition" :class="mode==='write' ? 'bg-primary/10 text-primary' : 'text-muted-foreground hover:text-foreground'" @click="mode='write'"><PenLine class="size-3.5" />Escribir</button>
        <button type="button" class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1.5 text-xs transition" :class="mode==='preview' ? 'bg-primary/10 text-primary' : 'text-muted-foreground hover:text-foreground'" @click="mode='preview'"><Eye class="size-3.5" />Preview</button>
      </div>
      <div v-if="mode==='write'" class="flex items-center gap-0.5 text-muted-foreground">
        <button type="button" class="rounded p-1.5 hover:bg-muted hover:text-foreground" title="Negrita" @click="wrap('**','**','texto')"><Bold class="size-3.5" /></button>
        <button type="button" class="rounded p-1.5 hover:bg-muted hover:text-foreground" title="Itálica" @click="wrap('*','*','texto')"><Italic class="size-3.5" /></button>
        <button type="button" class="rounded p-1.5 hover:bg-muted hover:text-foreground" title="Código" @click="wrap('`','`','code')"><Code class="size-3.5" /></button>
        <button type="button" class="rounded p-1.5 hover:bg-muted hover:text-foreground" title="Encabezado" @click="prefix('## ')"><Heading2 class="size-3.5" /></button>
        <button type="button" class="rounded p-1.5 hover:bg-muted hover:text-foreground" title="Lista" @click="prefix('- ')"><List class="size-3.5" /></button>
        <button type="button" class="rounded p-1.5 hover:bg-muted hover:text-foreground" title="Lista numerada" @click="prefix('1. ')"><ListOrdered class="size-3.5" /></button>
        <button type="button" class="rounded p-1.5 hover:bg-muted hover:text-foreground" title="Cita" @click="prefix('> ')"><Quote class="size-3.5" /></button>
        <button type="button" class="rounded p-1.5 hover:bg-muted hover:text-foreground" title="Link" @click="insertLink"><Link2 class="size-3.5" /></button>
      </div>
    </div>
    <div v-if="mode==='write'" class="relative">
      <textarea
        ref="area"
        :value="modelValue"
        :rows="rows"
        :disabled="disabled"
        :placeholder="placeholder"
        class="block w-full resize-y bg-transparent px-3 py-3 text-sm text-foreground outline-none placeholder:text-muted-foreground/70 disabled:cursor-not-allowed disabled:opacity-50"
        @input="onInput"
        @keydown="onKeydown"
        @click="refreshMentionState"
        @keyup="refreshMentionState"
      />
      <div v-if="mentionOpen" class="absolute left-3 top-3 z-30 w-64 rounded-md border border-border bg-[#111615] p-1 shadow-xl">
        <template v-if="mentionSuggestions.length">
          <button
            v-for="(name, idx) in mentionSuggestions"
            :key="name"
            type="button"
            class="flex w-full items-center gap-2 rounded px-2 py-1.5 text-left text-xs"
            :class="idx === mentionIndex ? 'bg-primary/10 text-primary' : 'text-foreground hover:bg-muted'"
            @mousedown.prevent="applyMention(name)"
          >
            <span class="font-medium">@{{ name }}</span>
          </button>
          <p class="px-2 pt-1 text-[10px] text-muted-foreground">Enter/Tab para mencionar</p>
        </template>
        <p v-else class="px-2 py-2 text-[11px] text-muted-foreground">Sin sugerencias. Puedes escribir <span class="text-primary">@alias</span> manualmente.</p>
      </div>
    </div>
    <div
      v-else
      class="min-h-[120px] px-3 py-3 text-sm leading-relaxed text-foreground/90"
      v-html="rendered"
    />
    <div class="border-t border-border px-3 py-1.5 text-[10px] text-muted-foreground">
      Markdown: **negrita**, *itálica*, `código`, listas, links. Menciona con <span class="text-primary">@alias</span>.
    </div>
  </div>
</template>
