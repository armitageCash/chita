<script setup lang="ts">
import { computed } from 'vue'
import { cn } from '@/lib/utils'

const props = withDefaults(defineProps<{
  variant?: 'default' | 'outline' | 'ghost'
  size?: 'default' | 'sm'
  class?: string
  disabled?: boolean
}>(), {
  variant: 'default',
  size: 'default',
  disabled: false,
})

const buttonClass = computed(() => cn(
  'inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-md font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-primary/70 disabled:pointer-events-none disabled:opacity-50',
  props.size === 'sm' ? 'h-8 px-3 text-xs' : 'h-9 px-4 text-sm',
  props.variant === 'default' && 'bg-primary text-primary-foreground hover:bg-emerald-300',
  props.variant === 'outline' && 'border border-border bg-card text-foreground hover:bg-muted',
  props.variant === 'ghost' && 'text-foreground hover:bg-muted',
  props.class,
))
</script>

<template>
  <button :class="buttonClass" :disabled="disabled">
    <slot />
  </button>
</template>
