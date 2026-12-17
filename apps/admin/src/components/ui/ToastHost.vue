<script setup lang="ts">
import { CheckCircle2, AlertCircle, Info, X } from '@lucide/vue'
import { dismissToast, toastStore } from '@/lib/toast'

function iconFor(tone: string) {
  if (tone === 'success') return CheckCircle2
  if (tone === 'error') return AlertCircle
  return Info
}

function toneClasses(tone: string) {
  if (tone === 'success') return 'border-primary/30 bg-[#101a16]/95 text-foreground shadow-[0_10px_30px_rgba(0,0,0,.35)]'
  if (tone === 'error') return 'border-red-500/30 bg-[#1a1212]/95 text-foreground shadow-[0_10px_30px_rgba(0,0,0,.35)]'
  return 'border-border bg-[#141918]/95 text-foreground shadow-[0_10px_30px_rgba(0,0,0,.35)]'
}

function iconClasses(tone: string) {
  if (tone === 'success') return 'text-primary'
  if (tone === 'error') return 'text-red-300'
  return 'text-sky-300'
}
</script>

<template>
  <div class="pointer-events-none fixed bottom-4 right-4 z-[80] flex w-[min(92vw,380px)] flex-col gap-2">
    <TransitionGroup name="toast">
      <div
        v-for="t in toastStore.items"
        :key="t.id"
        class="pointer-events-auto overflow-hidden rounded-lg border backdrop-blur"
        :class="toneClasses(t.tone)"
        role="status"
        aria-live="polite"
      >
        <div class="flex items-start gap-3 px-4 py-3">
          <component :is="iconFor(t.tone)" class="mt-0.5 size-4 shrink-0" :class="iconClasses(t.tone)" />
          <div class="min-w-0 flex-1">
            <p class="text-sm font-medium leading-5">{{ t.title }}</p>
            <p v-if="t.message" class="mt-1 whitespace-pre-wrap text-xs leading-5 text-muted-foreground">{{ t.message }}</p>
          </div>
          <button class="rounded-md p-1 text-muted-foreground hover:bg-white/5 hover:text-foreground" aria-label="Cerrar notificación" @click="dismissToast(t.id)">
            <X class="size-3.5" />
          </button>
        </div>
        <div class="h-0.5 w-full bg-white/5">
          <div class="toast-bar h-full" :class="t.tone === 'success' ? 'bg-primary/70' : t.tone === 'error' ? 'bg-red-400/70' : 'bg-sky-400/70'" :style="{ animationDuration: `${t.timeout}ms` }" />
        </div>
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
.toast-enter-active, .toast-leave-active { transition: all .2s ease; }
.toast-enter-from, .toast-leave-to { opacity: 0; transform: translateY(8px) scale(.98); }
.toast-bar { width: 100%; transform-origin: left; animation-name: toast-shrink; animation-timing-function: linear; animation-fill-mode: forwards; }
@keyframes toast-shrink { from { transform: scaleX(1); } to { transform: scaleX(0); } }
</style>
