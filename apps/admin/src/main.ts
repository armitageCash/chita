import { createApp } from 'vue'
import App from './App.vue'
import router from './router'
import './styles/globals.css'

async function hasValidSession(): Promise<boolean> {
  try {
    const response = await fetch('/api/session')
    return response.ok
  } catch {
    return false
  }
}

function renderSessionError(message: string) {
  const root = document.querySelector<HTMLElement>('#app')
  if (!root) return
  const safe = message
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;')
  const hint = 'Reinicia <code>chita --dashboard</code> y abre la URL completa que imprime en la terminal.'
  root.innerHTML = `
    <div class="session-gate">
      <div class="session-gate__card" role="alert" aria-live="polite">
        <div class="session-gate__icon" aria-hidden="true">
          <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <rect x="3" y="11" width="18" height="10" rx="2.2"></rect>
            <path d="M7 11V8a5 5 0 0 1 10 0v3"></path>
            <path d="M12 15v2"></path>
          </svg>
        </div>
        <p class="session-gate__eyebrow">Chita Admin</p>
        <h1 class="session-gate__title">No pudimos validar tu sesión</h1>
        <p class="session-gate__message">${safe}</p>
        <div class="session-gate__hint">${hint}</div>
        <p class="session-gate__brand">Acceso local protegido por enlace de sesión</p>
      </div>
    </div>
  `
}

async function startAdmin() {
  const token = new URLSearchParams(window.location.hash.slice(1)).get('chita_session')
  if (token) {
    window.history.replaceState(null, '', `${window.location.pathname}${window.location.search}`)
  }

  const sessionOk = await hasValidSession()
  if (!sessionOk) {
    if (!token) {
      throw new Error('Sesión no autenticada. Abre la URL de sesión que imprimió `chita --dashboard`.')
    }
    const response = await fetch('/api/auth/session', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ token }),
    })
    if (!response.ok) {
      throw new Error('El enlace de sesión no es válido o expiró. Reinicia `chita --dashboard` y abre la URL que imprime.')
    }
  }

  createApp(App).use(router).mount('#app')
}

void startAdmin().catch((cause: unknown) => {
  const message = cause instanceof Error ? cause.message : 'No se pudo iniciar una sesión segura'
  renderSessionError(message)
})
