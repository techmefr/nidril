// Says that a page was seen: its path and the site that led there. No cookie, no
// query, nothing about the visitor.
(() => {
  const HIDDEN = '*'
  const LONGEST = 80
  const DEEPEST = 10
  const LONG_NUMBER = 5
  const LONG_KEY = 12
  const LONGEST_WORD = 24
  const ALLOWED = /^[\w.~%-]+$/
  let last = null

  // What names a person, an order or a key is not the page.
  const isKey = (word) => (/^\d+$/.test(word) ? word.length >= LONG_NUMBER : word.length > LONGEST_WORD || (word.length >= LONG_KEY && /\d/.test(word)))
  const isShown = (part) => ALLOWED.test(part) && part.length <= LONGEST && !/%40/i.test(part) && !part.replace(/%[\da-f]{2}/gi, '').split(/[-_.~]/).some(isKey)

  const host = () => {
    try {
      const { hostname } = new URL(document.referrer)
      return hostname === location.hostname ? '' : hostname
    } catch {
      return ''
    }
  }

  const tell = () => {
    const parts = location.pathname.split('/').filter(Boolean).slice(0, DEEPEST)
    const path = `/${parts.map((part) => (isShown(part) ? part : HIDDEN)).join('/')}`
    if (path === last) return
    const from = last === null ? host() : ''
    last = path
    fetch(`/_nidril/visit?p=${path}${from ? `&r=${from}` : ''}`, { keepalive: true, cache: 'no-store' }).catch(() => {})
  }

  // Many applications change page without loading another.
  for (const name of ['pushState', 'replaceState']) {
    const change = history[name]
    history[name] = function (...given) {
      change.apply(this, given)
      tell()
    }
  }
  addEventListener('popstate', tell)
  if (!document.prerendering) tell()
  else document.addEventListener('prerenderingchange', tell, { once: true })
})()
