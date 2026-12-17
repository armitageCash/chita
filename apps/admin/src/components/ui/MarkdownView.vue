<script setup lang="ts">
import { computed } from 'vue'
const props = defineProps<{ content: string }>()
function escapeHtml(s: string) {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
}
const rendered = computed(() => {
  const src = props.content || ''
  if (!src.trim()) return '<p class="text-muted-foreground">Sin contenido.</p>'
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
  html = html.split(/\n{2,}/).map(block => {
    if (/^<(h\d|pre|blockquote|li)/.test(block.trim())) return block
    return `<p class="my-2 leading-relaxed">${block.replace(/\n/g,'<br/>')}</p>`
  }).join('\n')
  return html
})
</script>
<template>
  <div class="text-sm text-muted-foreground" v-html="rendered" />
</template>
