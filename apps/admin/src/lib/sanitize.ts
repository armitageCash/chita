import DOMPurify from 'dompurify'

const ALLOWED_TAGS = ['p', 'br', 'strong', 'b', 'em', 'i', 'h3', 'ul', 'ol', 'li', 'blockquote', 'a', 'code']
const ALLOWED_ATTR = ['href', 'target', 'rel']

export function sanitizeHtml(input: string): string {
  const clean = DOMPurify.sanitize(input || '', {
    ALLOWED_TAGS,
    ALLOWED_ATTR,
    FORBID_TAGS: ['script', 'style', 'iframe', 'object', 'embed', 'form', 'input', 'textarea', 'button'],
    FORBID_ATTR: ['style', 'onerror', 'onclick', 'onload'],
    ALLOW_DATA_ATTR: false,
  })

  // Ensure links are safe
  if (typeof window !== 'undefined') {
    const doc = new DOMParser().parseFromString(clean, 'text/html')
    for (const a of Array.from(doc.querySelectorAll('a'))) {
      const href = (a.getAttribute('href') || '').trim()
      const ok = /^(https?:\/\/|mailto:)/i.test(href)
      if (!ok) {
        a.removeAttribute('href')
      }
      a.setAttribute('rel', 'noopener noreferrer nofollow')
      a.setAttribute('target', '_blank')
    }
    return doc.body.innerHTML.trim()
  }
  return clean.trim()
}
