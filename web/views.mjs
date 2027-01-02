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

// What asks for attention, from what the controller already tells. The id
// changes when the thing happens again, so an acknowledgement does not hide it.
export function alerts(agents, jobs, seen = []) {
  const places = new Map(agents.map((agent) => [agent.agent, agent.place?.environment]))
  const list = []
  const add = (id, level, event, resource, agent, job, unit) =>
    list.push({ id, level, event, resource, environment: places.get(agent), job, agent, unit })
  for (const agent of agents) {
    if (!agent.online) add(`offline:${agent.agent}:${agent.seen_at}`, 'attention', 'alertOffline', agent.agent, agent.agent)
    const free = Number(agent.inventory?.disk_free_percent || 100)
    if (free < 10) add(`disk:${agent.agent}`, 'attention', 'alertDisk', agent.agent, agent.agent)
    if (agent.inventory?.reboot === 'required') add(`reboot:${agent.agent}`, 'attention', 'alertReboot', agent.agent, agent.agent)
  }
  const EVENTS = { unknown: ['verify', 'alertUnknown'], awaiting_approval: ['verify', 'alertApproval'], failed: ['attention', 'alertFailed'] }
  for (const agent of agents)
    for (const unit of crashed(agent)) add(`unit:${agent.agent}:${unit}`, 'attention', 'boardCrashed', `${unit} · ${agent.agent}`, agent.agent, undefined, unit)
  for (const job of jobs) {
    if (!EVENTS[job.state]) continue
    const [level, event] = EVENTS[job.state]
    add(`job:${job.id}:${job.state}`, level, event, `${job.agent} · #${job.id}`, job.agent, job.id)
  }
  return list.filter((alert) => !seen.includes(alert.id))
}

const crashed = (agent) => {
  const units = agent.inventory?.failed_units
  return !units || units === 'none' ? [] : units.split('+')
}

const RANK = { bad: 0, warn: 1, unknown: 2, ok: 3 }

// One row for each thing watched, what is wrong first.
export function board({ agents, jobs, releases, tiles }) {
  const rows = []
  const add = (level, name, kind, event, more = {}) => rows.push({ level, name, kind, event, detail: '', version: '', since: null, ...more })
  for (const agent of agents) {
    for (const unit of crashed(agent)) add('bad', unit, 'service', 'boardCrashed', { detail: agent.agent })
    const free = Number(agent.inventory?.disk_free_percent || 100)
    if (!agent.online) add('bad', agent.agent, 'server', 'boardOffline', { since: agent.seen_at })
    else {
      const reboot = agent.inventory?.reboot === 'required'
      if (free < 10) add('warn', agent.agent, 'server', 'alertDisk', { detail: `${100 - free} %` })
      if (reboot) add('warn', agent.agent, 'server', 'alertReboot')
      if (free >= 10 && !reboot) add('ok', agent.agent, 'server', 'boardOnline', { since: agent.seen_at })
    }
  }
  const latest = new Set()
  for (const release of releases ?? []) {
    if (latest.has(release.application)) continue
    latest.add(release.application)
    const [level, event] =
      release.state === 'failed'
        ? ['bad', 'boardDeployFailed']
        : release.state === 'unconfirmed'
          ? ['warn', 'boardUnconfirmed']
          : release.kind === 'rollback'
            ? ['warn', 'boardRolledBack']
            : ['ok', 'boardDeployed']
    add(level, release.application, 'application', event, { version: release.revision.slice(0, 7), since: release.at })
  }
  const EVENTS = { failed: ['bad', 'alertFailed'], unknown: ['warn', 'alertUnknown'], awaiting_approval: ['warn', 'alertApproval'] }
  for (const job of jobs) {
    const [verb, application, revision] = job.action.split(' ')
    if (EVENTS[job.state]) add(EVENTS[job.state][0], `#${job.id} ${job.action.slice(0, 40)}`, 'job', EVENTS[job.state][1], { detail: job.agent })
    else if (job.state === 'succeeded' && verb === 'rollback')
      add('warn', application, 'application', 'boardRolledBack', { detail: job.agent, version: (revision ?? '').slice(0, 7) })
  }
  for (const tile of tiles) add('unknown', tile.name, 'tool', 'boardUnwatched', { detail: tile.address, url: tile.url })
  return rows.sort((a, b) => RANK[a.level] - RANK[b.level])
}

// What can hold a database made apart. The first needs no word.
export const ENGINES = { postgresql: 'PostgreSQL', mariadb: 'MariaDB' }

export const CREATIONS = ['site', 'node', 'dockerfile', 'compose', 'image', 'database']

const HUB = 'docker.io'

// The registry a short name stands for, said in full: `nginx:1.27` is Docker Hub's.
export function fullImage(text) {
  const [first, ...rest] = text.split('/')
  if (!rest.length) return `${HUB}/library/${text}`
  return first.includes('.') ? text : `${HUB}/${text}`
}

// In MiB, the first being what a container is given without asking.
export const MEMORIES = ['512', '1024', '2048', '4096']

// The action of a creation, in the words the executor reads.
export function creationText(values) {
  const made = creationOf(values)
  return values.unrouted === 'yes' && ADDRESSLESS.includes(values.kind) ? `together ${values.name} + ${made} + unroute ${values.name}` : made
}

// Those that run by themselves, and may answer the applications of the host alone.
export const ADDRESSLESS = ['node', 'dockerfile', 'compose', 'image']

function creationOf({ kind, name, source, branch, database, cache, imageName, entry, innerPort, dataPath, engine, memory }) {
  if (kind === 'image') return ['create', kind, name, fullImage(imageName), innerPort, dataPath, memory && memory !== MEMORIES[0] ? `memory=${memory}` : null].filter(Boolean).join(' ')
  if (kind === 'dockerfile') return ['create', kind, name, source, branch || 'main', innerPort, dataPath].filter(Boolean).join(' ')
  if (kind === 'compose') return ['create', kind, name, source, branch || 'main', entry, innerPort].join(' ')
  if (kind === 'database') return ['create', kind, name, engine === 'mariadb' ? engine : null].filter(Boolean).join(' ')
  const words = ['create', kind, name, source, branch || 'main']
  if (kind === 'node' && database === 'yes') words.push('database')
  if (kind === 'node' && cache === 'yes') words.push('cache')
  return words.join(' ')
}
