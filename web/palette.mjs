import { matches } from './views.mjs'

// What the palette offers: a label, and what choosing it does.
export const found = (entries, query) => entries.filter((entry) => matches([entry.label], query))

export const step = (index, key, length) => {
  if (!length) return 0
  if (key === 'ArrowDown') return (index + 1) % length
  if (key === 'ArrowUp') return (index + length - 1) % length
  return index
}

// "/" opens it, except while something is being typed.
export const opens = (key, tag, busy) => key === '/' && !busy && !['INPUT', 'TEXTAREA', 'SELECT'].includes(tag)
