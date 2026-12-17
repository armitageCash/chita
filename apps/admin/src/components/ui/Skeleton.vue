<script setup lang="ts">
import { cn } from '@/lib/utils'
const props = defineProps<{ class?: string }>()
</script>
<template>
  <div :class="cn('animate-pulse rounded-md bg-white/[0.06]', props.class)" />
</template>
