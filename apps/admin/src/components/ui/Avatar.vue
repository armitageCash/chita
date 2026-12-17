<script setup lang="ts">
import { computed } from 'vue'

const props = withDefaults(defineProps<{ name?: string | null; src?: string | null; size?: 'sm' | 'md' }>(), {
  size: 'sm',
})

const initials = computed(() => {
  const n = (props.name || '').trim()
  if (!n) return '?'
  const parts = n.split(/[\s._-]+/).filter(Boolean)
  const letters = (parts.length >= 2 ? parts[0][0] + parts[1][0] : n.slice(0, 2)).toUpperCase()
  return letters
})

function hashColor(name: string) {
  let h = 0
  for (let i = 0; i < name.length; i++) h = (h * 31 + name.charCodeAt(i)) >>> 0
  const hue = h % 360
  return `hsl(${hue} 45% 28%)`
}
const bg = computed(() => hashColor((props.name || 'x').toLowerCase()))
const sizeCls = computed(() => props.size === 'md' ? 'size-7 text-[10px]' : 'size-5 text-[9px]')
</script>

<template>
  <span class="inline-flex shrink-0 items-center justify-center rounded-full border border-white/10 font-semibold text-foreground/90" :class="sizeCls" :style="{ backgroundColor: src ? 'transparent' : bg }" :title="name || undefined">
    <img v-if="src" :src="src" :alt="name || 'avatar'" class="h-full w-full rounded-full object-cover" />
    <span v-else>{{ initials }}</span>
  </span>
</template>
