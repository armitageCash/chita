<script setup lang="ts">
import { ref } from 'vue'
import { Tag, X } from '@lucide/vue'
import { cn } from '@/lib/utils'

const props = withDefaults(defineProps<{
  modelValue: string[]
  placeholder?: string
  disabled?: boolean
  class?: string
}>(), {
  placeholder: 'Escribe un label y presiona Enter o coma…',
  disabled: false,
})

const emit = defineEmits<{ 'update:modelValue': [value: string[]] }>()
const draft = ref('')

function normalize(v: string) { return v.trim().replace(/^,+|,+$/g, '').trim() }

function addFromDraft() {
  const raw = draft.value
  // split by comma
  const parts = raw.split(',').map(normalize).filter(Boolean)
  if (!parts.length) { draft.value = ''; return }
  const next = [...props.modelValue]
  for (const p of parts) {
    if (!next.includes(p)) next.push(p)
  }
  emit('update:modelValue', next)
  draft.value = ''
}

function onKeydown(e: KeyboardEvent) {
  if (e.key === 'Enter' || e.key === ',') {
    e.preventDefault()
    addFromDraft()
  } else if (e.key === 'Backspace' && !draft.value && props.modelValue.length) {
    emit('update:modelValue', props.modelValue.slice(0, -1))
  }
}

function removeAt(i: number) {
  const next = props.modelValue.slice()
  next.splice(i, 1)
  emit('update:modelValue', next)
}

function onBlur() {
  if (draft.value.trim()) addFromDraft()
}
</script>

<template>
  <div :class="cn('flex min-h-[44px] flex-wrap items-center gap-2 rounded-lg border border-border bg-[#0f1413] px-2.5 py-2 ring-primary/30 focus-within:ring-2', props.class)">
    <span v-for="(tag, i) in modelValue" :key="tag + '-' + i" class="inline-flex items-center gap-1.5 rounded-md border border-primary/20 bg-primary/10 px-2 py-1 text-xs text-primary">
      <Tag class="size-3" />
      <span>{{ tag }}</span>
      <button type="button" class="rounded p-0.5 text-primary/70 hover:bg-primary/15 hover:text-primary" :disabled="disabled" @click="removeAt(i)">
        <X class="size-3" />
      </button>
    </span>
    <input
      v-model="draft"
      type="text"
      :disabled="disabled"
      :placeholder="modelValue.length ? '' : placeholder"
      class="min-w-[140px] flex-1 bg-transparent text-sm text-foreground outline-none placeholder:text-muted-foreground/70 disabled:cursor-not-allowed"
      @keydown="onKeydown"
      @blur="onBlur"
    />
  </div>
</template>
