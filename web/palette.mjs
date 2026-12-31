import { matches } from './views.mjs'

// What the palette offers: a label, and what choosing it does.
export const found = (entries, query) => entries.filter((entry) => matches([entry.label], query))

export const step = (index, key, length) => {
  if (!length) return 0
  if (key === 'ArrowDown') return (index + 1) % length
  if (key === 'ArrowUp') return (index + length - 1) % length
  return index
}

// "/" opens everything, "p" the preferences, "a" the alerts, "c" creates, except
// while something is being typed.
export function opens({ key, ctrlKey, metaKey, altKey }, tag, busy) {
  if (busy || ctrlKey || metaKey || altKey || ['INPUT', 'TEXTAREA', 'SELECT'].includes(tag)) return null
  return { '/': 'all', p: 'prefs', a: 'alerts', c: 'create' }[key.toLowerCase()] ?? null
}
