import { isValue, isVariable } from './seal.mjs'

const NAME = /^[A-Za-z_][A-Za-z0-9_]*$/
const LEFT = /^(PORT|HOME|PATH|COMPOSE_.*|DOCKER_.*|PODMAN_.*)$/
const MOST_NAMES = 64
const LONGEST_NAMES = 1200
const LARGEST = 4000

// What follows the "=". Null when a quote is left open or something follows it.
function valueOf(text) {
  const quote = text[0]
  if (quote !== '"' && quote !== "'") return text.replace(/\s+#.*$/, '').trim()
  const end = text.indexOf(quote, 1)
  const rest = text.slice(end + 1).trim()
  if (end < 0 || (rest && !rest.startsWith('#'))) return null
  return text.slice(1, end)
}

// A .env file, read without keeping anything of it. Where a line is not
// understood only its number is told: it may hold a secret.
export function readDotenv(text, known = []) {
  const entries = []
  const left = []
  const problems = []
  const seen = new Set()
  text.replace(/^\uFEFF/, '').split(/\r?\n/).forEach((raw, index) => {
    const line = raw.trim().replace(/^export\s+/, '')
    if (!line || line.startsWith('#')) return
    const at = line.indexOf('=')
    const name = line.slice(0, Math.max(at, 0)).trim()
    const fail = (reason) => problems.push({ line: index + 1, name: NAME.test(name) ? name : null, reason })
    if (!NAME.test(name)) return fail('notUnderstood')
    if (LEFT.test(name)) return left.push(name)
    const value = valueOf(line.slice(at + 1).trim())
    if (value === null) return fail('notUnderstood')
    if (!isVariable(name) || !isValue(value)) return fail('notAccepted')
    if (seen.has(name)) return fail('twice')
    seen.add(name)
    entries.push({ name, value, isNew: !known.includes(name) })
  })
  const size = new TextEncoder().encode(entries.map((entry) => entry.value).join('\n')).length
  const isTooLarge = entries.length > MOST_NAMES || entries.map((entry) => entry.name).join(',').length > LONGEST_NAMES || size > LARGEST
  return { entries, left, problems, isTooLarge }
}
