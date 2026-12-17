<script setup lang="ts">
import { onMounted, ref, watch } from 'vue'
import { Bold, Italic, List, ListOrdered, Link2, Heading2, Quote } from '@lucide/vue'
import { sanitizeHtml } from '@/lib/sanitize'

const props = defineProps<{ modelValue: string; placeholder?: string }>()
const emit = defineEmits<{ (e: 'update:modelValue', value: string): void }>()

const editor = ref<HTMLElement | null>(null)
const focused = ref(false)

function syncFromModel() {
  if (!editor.value) return
  const next = props.modelValue || ''
  if (editor.value.innerHTML !== next) editor.value.innerHTML = next
}

function normalizeHtml(html: string) {
  const trimmed = (html || '').replace(/<p><br><\/p>/g, '').trim()
  return trimmed === '<br>' ? '' : trimmed
}

function emitValue(sanitize = false) {
  if (!editor.value) return
  let html = normalizeHtml(editor.value.innerHTML)
  if (sanitize) html = sanitizeHtml(html)
  emit('update:modelValue', html)
}

function cmd(command: string, value?: string) {
  editor.value?.focus()
  document.execCommand(command, false, value)
  emitValue()
}

function addLink() {
  const url = window.prompt('URL del enlace:', 'https://')
  if (!url) return
  cmd('createLink', url)
}

function onPaste(e: ClipboardEvent) {
  // keep paste as plain text to avoid messy markup
  e.preventDefault()
  const text = e.clipboardData?.getData('text/plain') ?? ''
  document.execCommand('insertText', false, text)
}

onMounted(syncFromModel)
watch(() => props.modelValue, () => { if (!focused.value) syncFromModel() })
</script>

<template>
  <div class="rounded-md border border-border bg-card focus-within:ring-2 focus-within:ring-primary/30">
    <div class="flex flex-wrap items-center gap-1 border-b border-border px-2 py-1.5">
      <button type="button" class="rounded p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground" title="Negrita" @mousedown.prevent @click="cmd('bold')"><Bold class="size-3.5" /></button>
      <button type="button" class="rounded p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground" title="Cursiva" @mousedown.prevent @click="cmd('italic')"><Italic class="size-3.5" /></button>
      <button type="button" class="rounded p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground" title="Encabezado" @mousedown.prevent @click="cmd('formatBlock', '<h3>')"><Heading2 class="size-3.5" /></button>
      <button type="button" class="rounded p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground" title="Lista" @mousedown.prevent @click="cmd('insertUnorderedList')"><List class="size-3.5" /></button>
      <button type="button" class="rounded p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground" title="Lista numerada" @mousedown.prevent @click="cmd('insertOrderedList')"><ListOrdered class="size-3.5" /></button>
      <button type="button" class="rounded p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground" title="Cita" @mousedown.prevent @click="cmd('formatBlock', '<blockquote>')"><Quote class="size-3.5" /></button>
      <button type="button" class="rounded p-1.5 text-muted-foreground hover:bg-muted hover:text-foreground" title="Enlace" @mousedown.prevent @click="addLink"><Link2 class="size-3.5" /></button>
    </div>
    <div class="relative">
      <div
        ref="editor"
        contenteditable="true"
        class="rich-editor min-h-[120px] px-3 py-2 text-xs text-foreground outline-none"
        @input="emitValue(false)"
        @focus="focused = true"
        @blur="focused = false; emitValue(true)"
        @paste="onPaste"
      />
      <div v-if="!modelValue" class="pointer-events-none absolute left-3 top-2 text-xs text-muted-foreground">{{ placeholder || 'Escribe notas del release…' }}</div>
    </div>
  </div>
</template>

<style scoped>
.rich-editor :deep(h3) { font-size: 0.9rem; font-weight: 600; margin: 0.25rem 0; }
.rich-editor :deep(ul) { list-style: disc; padding-left: 1.25rem; margin: 0.25rem 0; }
.rich-editor :deep(ol) { list-style: decimal; padding-left: 1.25rem; margin: 0.25rem 0; }
.rich-editor :deep(blockquote) { border-left: 2px solid rgba(62,207,142,.4); padding-left: .6rem; color: #a8b3ad; margin: .25rem 0; }
.rich-editor :deep(a) { color: #3ecf8e; text-decoration: underline; }
.rich-editor :deep(p) { margin: 0.15rem 0; }
</style>
