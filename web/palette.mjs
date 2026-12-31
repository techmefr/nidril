import { matches } from './views.mjs'

// What the palette offers: a label, and what choosing it does.
export const found = (entries, query) => entries.filter((entry) => matches([entry.label], query))

export const step = (index, key, length) => {
  if (!length) return 0
  if (key === 'ArrowDown') return (index + 1) % length
  if (key === 'ArrowUp') return (index + length - 1) % length
  return index
}

// One key opens it, "/" for everything and "n" for what can be created,
// except while something is being typed.
export function opens({ key, ctrlKey, metaKey, altKey }, tag, busy) {
  if (busy || ctrlKey || metaKey || altKey || ['INPUT', 'TEXTAREA', 'SELECT'].includes(tag)) return null
  return key === '/' ? 'all' : key.toLowerCase() === 'n' ? 'new' : null
}
