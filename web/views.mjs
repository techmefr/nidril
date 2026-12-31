// What each screen shows, worked out from the API answers. No DOM here.

export const VERBS = ['read', 'read-secret', 'plan', 'deploy', 'rollback', 'approve', 'grant']
const CANCELLABLE = ['requested', 'planned', 'awaiting_approval', 'queued', 'running']

export function jobCommands(state) {
  if (state === 'unknown') return ['applied', 'notApplied']
  if (state === 'awaiting_approval') return ['approve', 'cancel']
  return CANCELLABLE.includes(state) ? ['cancel'] : []
}

// What a new job may be; each but the first and `ports` names something.
export const KINDS = ['diagnose', 'status', 'rollback', 'logs', 'inspect', 'ports', 'start', 'stop', 'restart']

export function actionText({ kind, application, revision }) {
  if (['status', 'logs', 'inspect', 'start', 'stop', 'restart'].includes(kind)) return `${kind} ${application}`
  if (kind === 'ports') return 'ports'
  if (kind === 'rollback') return `rollback ${application} ${revision}`
  return 'diagnose'
}

export function ruleBody(values) {
  const body = {}
  for (const [name, value] of Object.entries(values)) {
    if (value !== '' && value !== null) body[name] = value
  }
  return body
}

export const scopeText = (rule) =>
  [rule.organisation, rule.project, rule.environment, rule.host, rule.resource]
    .map((part) => part ?? '*')
    .join(' / ')

export const toHex = (bytes) => [...bytes].map((b) => b.toString(16).padStart(2, '0')).join('')

export function fromHex(text) {
  if (text.length % 2 !== 0 || !/^[0-9a-f]*$/.test(text)) throw new Error('not hexadecimal')
  return Uint8Array.from({ length: text.length / 2 }, (_, i) => parseInt(text.slice(i * 2, i * 2 + 2), 16))
}

export function memoryUsed(inventory) {
  const total = Number(inventory.memory_kb)
  const free = Number(inventory.memory_free_kb)
  if (!(total > 0) || !(free >= 0)) return null
  return Math.round(((total - free) / total) * 100)
}

export function matches(texts, query) {
  const wanted = query.trim().toLowerCase()
  return !wanted || texts.some((text) => String(text).toLowerCase().includes(wanted))
}

// Only web links become tiles: a file is edited by hand, and a script address
// would run in the console.
export function serviceTiles(list) {
  if (!Array.isArray(list)) return []
  return list.flatMap(({ name, url, project } = {}) => {
    if (typeof name !== 'string' || typeof url !== 'string' || !/^https?:\/\//i.test(url)) return []
    const tile = { name, url, address: url.replace(/^https?:\/\//i, '').replace(/\/.*$/, '') }
    return [typeof project === 'string' && project ? { ...tile, project } : tile]
  })
}

export function projects(tiles) {
  const groups = new Map()
  for (const tile of tiles) {
    const name = tile.project ?? null
    groups.set(name, [...(groups.get(name) ?? []), tile])
  }
  return [...groups]
    .map(([name, services]) => ({ name, services }))
    .sort((a, b) => (a.name === null) - (b.name === null))
}

const average = (values) => {
  const known = values.filter((value) => value !== null)
  return known.length ? Math.round(known.reduce((sum, value) => sum + value, 0) / known.length) : null
}

export function usage(agents) {
  const online = agents.filter((agent) => agent.online)
  return {
    memory: average(online.map((agent) => memoryUsed(agent.inventory))),
    disk: average(
      online.map((agent) => (agent.inventory.disk_free_percent ? 100 - Number(agent.inventory.disk_free_percent) : null)),
    ),
  }
}
