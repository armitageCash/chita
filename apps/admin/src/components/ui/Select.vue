<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { Check, ChevronDown } from '@lucide/vue'
import { cn } from '@/lib/utils'

type Option = { label: string; value: string; hint?: string }

const props = withDefaults(defineProps<{
  modelValue: string
  options: Option[]
  placeholder?: string
  disabled?: boolean
  class?: string
}>(), {
  placeholder: 'Seleccionar…',
  disabled: false,
})

const emit = defineEmits<{ 'update:modelValue': [value: string] }>()

const open = ref(false)
const root = ref<HTMLElement | null>(null)

const selected = computed(() => props.options.find((o) => o.value === props.modelValue) ?? null)

function toggle() {
  if (!props.disabled) open.value = !open.value
}

function choose(value: string) {
  emit('update:modelValue', value)
  open.value = false
}

function onDocClick(event: MouseEvent) {
  if (root.value && !root.value.contains(event.target as Node)) open.value = false
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === 'Escape') open.value = false
}

onMounted(() => {
  document.addEventListener('mousedown', onDocClick)
  document.addEventListener('keydown', onKeydown)
})
onBeforeUnmount(() => {
  document.removeEventListener('mousedown', onDocClick)
  document.removeEventListener('keydown', onKeydown)
})
</script>

<template>
  <div ref="root" :class="cn('relative', props.class)">
    <button
      type="button"
      :disabled="disabled"
      class="flex w-full items-center justify-between gap-3 rounded-lg border border-border bg-[#0f1413] px-3 py-2.5 text-left text-sm text-foreground shadow-sm outline-none transition hover:border-primary/40 focus:ring-2 focus:ring-primary/30 disabled:cursor-not-allowed disabled:opacity-50"
      :class="open ? 'border-primary/50 ring-2 ring-primary/20' : ''"
      @click="toggle"
    >
      <span class="min-w-0 truncate" :class="selected ? 'text-foreground' : 'text-muted-foreground'">
        {{ selected ? selected.label : placeholder }}
      </span>
      <ChevronDown class="size-4 shrink-0 text-muted-foreground transition-transform" :class="open ? 'rotate-180 text-primary' : ''" />
    </button>

    <div
      v-if="open"
      class="absolute z-30 mt-2 max-h-64 w-full overflow-auto rounded-lg border border-border bg-[#121817] p-1 shadow-2xl shadow-black/40"
      role="listbox"
    >
      <div v-if="!options.length" class="px-3 py-2 text-xs text-muted-foreground">No hay opciones disponibles</div>
      <button
        v-for="option in options"
        :key="option.value"
        type="button"
        role="option"
        :aria-selected="option.value === modelValue"
        class="flex w-full items-center gap-3 rounded-md px-3 py-2 text-left text-sm transition hover:bg-primary/10 hover:text-foreground"
        :class="option.value === modelValue ? 'bg-primary/[0.08] text-foreground' : 'text-muted-foreground'"
        @click="choose(option.value)"
      >
        <span class="min-w-0 flex-1">
          <span class="block truncate">{{ option.label }}</span>
          <span v-if="option.hint" class="block truncate text-[11px] text-muted-foreground">{{ option.hint }}</span>
        </span>
        <Check v-if="option.value === modelValue" class="size-4 shrink-0 text-primary" />
      </button>
    </div>
  </div>
</template>
