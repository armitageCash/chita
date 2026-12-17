import { reactive } from 'vue'

export type ToastTone = 'success' | 'error' | 'info'

export type ToastItem = {
  id: number
  tone: ToastTone
  title: string
  message?: string
  timeout: number
}

type ToastInput = {
  tone?: ToastTone
  title: string
  message?: string
  timeout?: number
}

let seq = 1

export const toastStore = reactive({
  items: [] as ToastItem[],
})

export function pushToast(input: ToastInput) {
  const item: ToastItem = {
    id: seq++,
    tone: input.tone ?? 'info',
    title: input.title,
    message: input.message,
    timeout: input.timeout ?? 3200,
  }
  toastStore.items.push(item)
  if (item.timeout > 0) {
    window.setTimeout(() => dismissToast(item.id), item.timeout)
  }
  return item.id
}

export function dismissToast(id: number) {
  const i = toastStore.items.findIndex(t => t.id === id)
  if (i >= 0) toastStore.items.splice(i, 1)
}

export const toast = {
  success(title: string, message?: string, timeout?: number) { return pushToast({ tone: 'success', title, message, timeout }) },
  error(title: string, message?: string, timeout?: number) { return pushToast({ tone: 'error', title, message, timeout }) },
  info(title: string, message?: string, timeout?: number) { return pushToast({ tone: 'info', title, message, timeout }) },
}
