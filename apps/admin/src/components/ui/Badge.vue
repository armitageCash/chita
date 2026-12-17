<script setup lang="ts">
import { computed } from 'vue'
import { cn } from '@/lib/utils'

const props = withDefaults(defineProps<{
  variant?: 'default' | 'success' | 'warning' | 'muted' | 'outline' | 'merged' | 'danger'
  class?: string
}>(), {
  variant: 'default',
})

const variantClass = computed(() => ({
  default: 'border-transparent bg-emerald-500/15 text-emerald-300',
  success: 'border-transparent bg-emerald-500/15 text-emerald-300',
  warning: 'border-transparent bg-amber-400/15 text-amber-200',
  muted: 'border-transparent bg-muted text-muted-foreground',
  outline: 'border-border bg-transparent text-foreground',
  merged: 'border-transparent bg-violet-500/20 text-violet-200',
  danger: 'border-transparent bg-red-500/15 text-red-200',
}[props.variant]))
</script>

<template>
  <span :class="cn('inline-flex items-center gap-1.5 rounded-full border px-2.5 py-0.5 text-xs font-medium leading-5', variantClass, props.class)">
    <slot />
  </span>
</template>
