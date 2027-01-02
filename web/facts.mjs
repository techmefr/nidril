import { fullImage, memoryUsed, serviceTiles } from './views.mjs'

const UNITS = ['nidril-app-', 'podman-', 'docker-']
const PERCENT = 100
const READINGS = ['found', 'mesh', 'draw', 'nas', 'uplink', 'domains', 'devices', 'capabilities', 'declared', 'ports', 'status', 'inspect', 'logs', 'find', 'uses', 'vulnerabilities', 'explanation', 'decisions', 'probes', 'signin', 'metrics', 'requests', 'speed', 'visits', 'certificates', 'audit', 'disks', 'space', 'silences', 'signals', 'units', 'accounts', 'support', 'system', 'generations', 'scripts', 'events', 'firewall', 'backups', 'databases', 'dns', 'variables', 'blocked', 'updates', 'previews', 'stages', 'pages', 'copies', 'builds', 'build']
const CHANGES = ['reader', 'trust', 'distrust', 'after', 'adopt', 'peer', 'part', 'serve', 'unserve', 'reach', 'unreach', 'borrow', 'unborrow', 'protect', 'unprotect', 'propose', 'indicate', 'rule', 'scrape', 'connect', 'cache', 'path', 'unpath', 'unroute', 'vouch', 'warn', 'mount', 'unmount', 'label', 'files', 'silence', 'unsilence', 'mail', 'resend', 'script', 'upgrade', 'generation', 'create', 'update', 'use', 'route', 'redirect', 'unredirect', 'join', 'leave', 'share', 'unshare', 'follow', 'hold', 'measure', 'audience', 'announce', 'withdraw', 'forward', 'unforward', 'maintain', 'before', 'proxy', 'header', 'unheader', 'push', 'key', 'unkey', 'sleep', 'suspend', 'resume', 'recipe', 'hook', 'unhook', 'attach', 'detach', 'limit', 'refuse', 'admit', 'previews', 'stages', 'advance', 'abandon', 'pages', 'drop', 'halt', 'rebuild', 'promote', 'freeze', 'thaw', 'images', 'copies', 'refresh', 'schedule', 'unschedule', 'open', 'close', 'remove', 'restore', 'lend', 'recall', 'load', 'point', 'unpoint', 'rollback', 'start', 'stop', 'restart', 'unblock', 'postpone', 'accept', 'reopen']

export const readingKey = (agent, action) => `${agent} ${action}`

export function shortName(unit) {
  const prefix = UNITS.find((one) => unit.startsWith(one)) ?? ''
  return unit.slice(prefix.length)
}

const newestFirst = (jobs) => [...jobs].sort((a, b) => b.id - a.id)

// A part of a journal being watched: it is read once, by whoever asked.
const SLICE = /^build \S+ \d+ \d+$/

export function latestReadings(jobs) {
  const found = new Map()
  for (const job of newestFirst(jobs)) {
    const key = readingKey(job.agent, job.action)
    if (job.state !== 'succeeded' || SLICE.test(job.action) || !READINGS.includes(job.action.split(' ')[0]) || found.has(key)) continue
    found.set(key, job.id)
  }
  return found
}

export function pairs(output) {
  const values = {}
  for (const line of (output ?? '').split(/\n/)) {
    const at = line.indexOf('=')
    if (at > 0) values[line.slice(0, at)] = line.slice(at + 1)
  }
  return values
}

// Scripts have their own screen: they are not services.
export const SCRIPT_UNIT = 'nidril-script-'

const names = (text) => (text ?? '').split(',').filter(Boolean)

export function capabilities(output) {
  const values = pairs(output)
  return { shares: names(values.shares), applications: names(values.applications), services: names(values.services).filter((unit) => !unit.startsWith(SCRIPT_UNIT)), hasScripts: values.scripts === 'on', canDraw: values.draws === 'on', hasDevices: values.devices === 'on', hasUplink: values.uplink === 'on', hasMesh: values.mesh === 'on', nas: names(values.nas), hasDomains: values.domains === 'on', hasFound: values.found === 'on', hasEvents: values.events === 'on', hasSilences: values.silences === 'on', hasSignals: values.signals === 'on', canForesee: values.rules === 'on', managed: names(values.managed), changes: names(values.changes), scanned: names(values.scanned), explained: names(values.explained), built: names(values.builds), followed: names(values.visited), isProbed: values.probes === 'on', canFind: values.find === 'on', hasSignin: values.signin === 'on', isMeasured: values.metrics === 'on', isCounted: values.requests === 'on', isTimed: values.speed === 'on', isCertified: values.certificates === 'on', isAudited: values.audit === 'on', hasDisks: values.disks === 'on', hasSpace: values.space === 'on', hasAccounts: values.accounts === 'on', hasSupport: values.support === 'on', hasSystem: values.system === 'on', hasGenerations: values.generations === 'on', hasComponents: values.components === 'on', hasFirewall: values.firewall === 'on', isSaved: values.backups === 'on', isLending: values.databases === 'on', isPointing: values.dns === 'on', hasVariables: values.variables === 'on', hasGuard: values.guard === 'on', hasUpdates: values.updates === 'on', hasPreviews: values.previews === 'on', hasStages: values.stages === 'on', hasPages: values.pages === 'on', hasCopies: values.copies === 'on', canDecide: values.decisions === 'on' }
}

export const PACES = ['5min', '15min', '30min', 'hourly', 'daily', 'weekly', 'monthly', 'never', 'always']
// Scripts of package.json, or commands that an image declares under a label.
export const hasTasks = (kind) => kind === 'node' || kind === 'dockerfile'

export const isScript = (text) => /^[a-z][a-z0-9-]{0,39}$/.test(text)

// How a task ended the last time. One that never ran has no end, and no success.
export function lastRun(output) {
  const values = pairs(output)
  const at = quantity(/^@(\d+)$/.exec(values.ExecMainExitTimestamp ?? '')?.[1])
  if (values.ActiveState === 'active' || values.ActiveState === 'activating') return { state: 'running', at: null }
  if (!at) return { state: output ? 'neverRun' : 'unmeasured', at: null }
  return { state: values.Result === 'success' ? 'succeeded' : 'failed', at }
}

const BUILD_STATES = ['queued', 'running', 'succeeded', 'skipped', 'failed', 'cancelled', 'unknown']
const LIVE = 'live'

// The publications of an application, the newest first, whatever asked for them.
export function builds(output, now) {
  return (output ?? '')
    .split('\n')
    .map((line) => line.split(' '))
    .filter((words) => words.length === 7 && quantity(words[0]) !== null && BUILD_STATES.includes(words[1]))
    .map(([id, state, place, commit, ...times]) => {
      const [asked, started, ended] = times.map(quantity)
      const until = ended ?? (state === 'running' ? now : null)
      return { id: Number(id), state, preview: place === LIVE ? null : place, commit: commit === '-' ? null : commit, asked, seconds: started === null || until === null ? null : Math.max(0, Math.round(until - started)) }
    })
}

const STEPS = ['fetch', 'install', 'build', 'before', 'check', 'switch', 'after']
const ENDLESS = ['queued', 'running']
const MOST_LINES = 5000
const FAULT = /\b(errors?|err!|fail(ed|ure|s)?|fatal|panic(ked)?|exception|denied|cannot|not found)\b|ERR_|✖|✘/i

// What a journal says from a line on, with the steps and where to go on.
export function buildSlice(output) {
  const [head, ...rest] = (output ?? '').split('\n\n')
  const values = pairs(head)
  const [from, next, last] = [values.from, values.next, values.last].map(quantity)
  if (!BUILD_STATES.includes(values.state) || [from, next, last].includes(null)) return null
  const steps = head
    .split('\n')
    .filter((line) => line.startsWith('step='))
    .map((line) => line.slice('step='.length).split(' '))
    .filter(([name, begun]) => STEPS.includes(name) && quantity(begun) !== null)
    .map(([name, begun, over, state]) => ({ name, begun: quantity(begun), over: quantity(over), state: BUILD_STATES.includes(state) ? state : 'unknown' }))
  return { state: values.state, from, next, last, steps, lines: rest.join('\n\n').split('\n').slice(0, next - from) }
}

// A build being watched, once this slice came. Lines that went before they were
// read are counted, not passed over in silence.
export function watchedNext(run, slice) {
  const missed = slice.from - run.next
  const lines = [...run.lines, ...(missed > 0 ? [{ missed }] : []), ...slice.lines].slice(-MOST_LINES)
  return { lines, steps: slice.steps, state: slice.state, next: slice.next, last: slice.last }
}

export const isWatchOver = (run) => !ENDLESS.includes(run.state) && run.next >= run.last
export const isFault = (line) => FAULT.test(line)

export function watchedLines({ lines, words, isErrorsOnly }) {
  const wanted = words.trim().toLowerCase()
  if (!wanted && !isErrorsOnly) return lines
  return lines.filter((line) => typeof line === 'string' && line.toLowerCase().includes(wanted) && (!isErrorsOnly || isFault(line)))
}

// Where it stopped, for one that did not go to its end.
export const stoppedAt = ({ state, steps }) => (['failed', 'cancelled'].includes(state) ? (steps.at(-1)?.name ?? null) : null)

// The report comes last: what the build itself wrote never takes its place.
export function buildDigest({ state, lines }) {
  if (state !== 'succeeded') return null
  const line = lines.findLast((one) => typeof one === 'string' && /^sha256=[0-9a-f]{64}$/.test(one))
  return line?.slice('sha256='.length) ?? null
}

// The publication that answers an order is the first newer than what there was.
export const lastLive = (output) => Math.max(0, ...builds(output).filter((one) => one.preview === null).map((one) => one.id))
export function answered(output, last) {
  const newer = builds(output).filter((one) => one.preview === null && one.id > last)
  const state = newer.sort((one, other) => one.id - other.id)[0]?.state ?? null
  return state === 'skipped' ? 'succeeded' : state
}

export function tally(results) {
  const done = results.filter((one) => one.state === 'succeeded').length
  return { done, rest: results.length - done }
}

// What names of variables say of themselves, as the host reads them.
export const PUBLIC_STARTS = ['VITE_', 'NEXT_PUBLIC_', 'NUXT_PUBLIC_', 'PUBLIC_', 'REACT_APP_', 'VUE_APP_', 'GATSBY_', 'EXPO_PUBLIC_']
const SECRET_WORDS = ['SECRET', 'SERVICE', 'PRIVATE', 'PASSWORD', 'ADMIN', 'MASTER', 'ROOT']
const MOST_BORROWED = 12

// `ANON_KEY, PROJECT_ID` with what the framework wants in front: the words of
// the action, or null when one of them would not be given.
// The address of what has none outside is for the application, not for its visitors.
export function borrowing(names, start, address, isHidden = false) {
  const asked = names.split(/[\s,]+/).filter(Boolean)
  const isSafe = (name) => /^[A-Za-z_][A-Za-z0-9_]*$/.test(name) && !SECRET_WORDS.some((word) => name.toUpperCase().includes(word))
  const isNamed = (name) => /^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(name)
  const given = [...(address ? [['address', `${isHidden ? '' : start}${address}`]] : []), ...asked.map((name) => [name, `${start}${name}`])]
  const isFit = given.length > 0 && given.length <= MOST_BORROWED && asked.every(isSafe) && given.every(([, to]) => isNamed(to)) && new Set(given.map(([, to]) => to)).size === given.length
  return isFit ? given.map(([from, to]) => `${from}=${to}`).join(',') : null
}

// Every label, with what bears it on all hosts.
export function labelled({ agents, readings }) {
  const groups = new Map()
  for (const { agent } of agents) {
    for (const [name, labels] of declared(readings.get(readingKey(agent, 'declared'))?.output).labels) {
      for (const label of labels) groups.set(label, [...(groups.get(label) ?? []), { agent, name }])
    }
  }
  return [...groups].map(([label, members]) => ({ label, members })).sort((one, other) => one.label.localeCompare(other.label))
}

// What goes live is refused until then, and why.
export function freeze(output, now) {
  const [, until, reason] = /^frozen (\d+) (.+)$/m.exec(output ?? '') ?? []
  return until !== undefined && Number(until) > now ? { until: Number(until), reason } : null
}

export const FREEZE_HOURS = { freeze_4: 4, freeze_24: 24, freeze_72: 72, freeze_168: 168, freeze_336: 336 }

// One line of a few words, as the host accepts it.
const MOST_CIRCLES = 8
// Groups of the sign-in, as the host accepts them. None at all opens to whoever signs in.
export function circles(text) {
  const groups = [...new Set(text.split(/[\s,]+/).filter(Boolean))].sort()
  return groups.length <= MOST_CIRCLES && groups.every((group) => /^[a-z][a-z0-9-]{0,39}$/.test(group)) ? groups : null
}

export function fewWords(text) {
  const words = text.split(/\s+/).filter(Boolean)
  const isShort = words.length > 0 && words.length <= 24 && words.every((word) => [...word].length <= 32)
  const reason = words.join(' ')
  return isShort && new TextEncoder().encode(reason).length < 800 ? reason : null
}

const PUBLIC_KEY = /^(ssh-ed25519|sk-ssh-ed25519@openssh\.com|ecdsa-sha2-nistp256) (AAAA[A-Za-z0-9+/]+=*)(\s|$)/
// The line of a `.pub` file, without the comment at its end.
export function publicKey(text) {
  const found = PUBLIC_KEY.exec(text.trim())
  return found ? `${found[1]} ${found[2]}` : null
}

const isWithin = (text, most) => /^[1-9]\d*$/.test(text) && Number(text) <= most
export const isBody = (text) => isWithin(text, 2048)
export const isDelay = (text) => isWithin(text, 3600)

const OWN_HEADERS = ['connection', 'content-encoding', 'content-length', 'content-type', 'date', 'keep-alive', 'location', 'server', 'set-cookie', 'trailer', 'transfer-encoding', 'upgrade']
export const isHeader = (text) => /^[A-Za-z][A-Za-z0-9-]{0,63}$/.test(text) && !OWN_HEADERS.includes(text.toLowerCase())
export const isHeaderValue = (text) => /^[ -~]{1,1000}$/.test(text) && !/[$\\]/.test(text)

// Half of them took less: one slow build does not hide the others.
export function usualTime(list) {
  const times = list.filter(({ state, seconds }) => state === 'succeeded' && seconds !== null).map(({ seconds }) => seconds).sort((a, b) => a - b)
  return times.length ? times[Math.floor((times.length - 1) / 2)] : null
}

// What is told of any host without having been asked for.
export const USUAL_ALERTS = ['disk', 'memory', 'load', 'failures']

const MOUNTED = /^(\/[A-Za-z0-9._][A-Za-z0-9._-]*)+$/

// A folder of a container, and never its root.
export const isMountable = (text) => MOUNTED.test(text) && !text.split('/').some((part) => part === '.' || part === '..')

// The containers whose files another one may be shown.
export const isBoxed = (kind) => kind === 'dockerfile' || kind === 'image'

export function declared(output) {
  const lines = (output ?? '').split('\n').filter(Boolean)
  const status = lines.find((line) => line.startsWith('status='))?.slice('status='.length) ?? null
  const items = lines
    .filter((line) => !/^[a-z]+=/.test(line))
    .map((line) => line.split(' '))
    .map(([name, kind, tool]) => ({ name, kind, tool }))
  const routes = new Map(
    lines
      .filter((line) => line.startsWith('route='))
      .map((line) => line.slice('route='.length).split(' '))
      .map(([name, domain, reach]) => [name, { domain, isPublic: reach === 'public' }]),
  )
  const unrouted = new Set(lines.filter((line) => line.startsWith('unrouted=')).map((line) => line.slice('unrouted='.length)))
  const joined = new Set(lines.filter((line) => line.startsWith('join=')).map((line) => line.slice('join='.length)))
  const among = new Map(lines.filter((line) => line.startsWith('among=')).map((line) => line.slice('among='.length).split(' ')).filter(([name, groups]) => name && groups).map(([name, groups]) => [name, groups.split(',')]))
  const followed = new Set(lines.filter((line) => line.startsWith('follow=')).map((line) => line.slice('follow='.length)))
  const previewed = new Set(lines.filter((line) => line.startsWith('previews=')).map((line) => line.slice('previews='.length)))
  const staged = new Map(lines.filter((line) => line.startsWith('stages=')).map((line) => line.slice('stages='.length).split(' ')).filter(([name, steps, pace]) => name && steps && pace).map(([name, steps, pace]) => [name, { steps, pace }]))
  const kept = new Map(lines.filter((line) => line.startsWith('pages=')).map((line) => line.slice('pages='.length).split(' ')).filter(([name, minutes]) => name && quantity(minutes)))
  const resized = new Map(lines.filter((line) => line.startsWith('images=')).map((line) => line.slice('images='.length).split(' ')).filter(([name, widths, qualities]) => name && widths && qualities).map(([name, widths, qualities, ...origins]) => [name, { widths, qualities, origins }]))
  const copied = new Map(lines.filter((line) => line.startsWith('copies=')).map((line) => line.slice('copies='.length).split(' ')).filter(([name, seconds, page]) => name && quantity(seconds) && page).map(([name, seconds, ...paths]) => [name, { seconds, paths }]))
  const suspended = new Set(lines.filter((line) => line.startsWith('suspended=')).map((line) => line.slice('suspended='.length)))
  const schedules = lines.filter((line) => line.startsWith('schedule=')).map((line) => line.slice('schedule='.length).split(' ')).filter(([name, script, pace]) => name && script && PACES.includes(pace)).map(([name, script, pace]) => ({ name, script, pace, isSuspended: suspended.has(`${name} ${script}`) }))
  const measured = new Set(lines.filter((line) => line.startsWith('measured=')).map((line) => line.slice('measured='.length)))
  const connected = lines.filter((line) => line.startsWith('connected=')).map((line) => line.slice('connected='.length).split(' ')).map(([name, share, folder]) => ({ name, share, folder }))
  const indicated = lines.map((line) => /^indicator=(\S+) (\S+) (\S+) (\S+)(?: (\S+) (\S+))?$/.exec(line)).filter(Boolean).map(([, name, label, path, field, header = null, variable = null]) => ({ name, label, path, field, header, variable }))
  const ruled = lines.map((line) => /^rule=(\S+) (\S+) (.+)$/.exec(line)).filter(Boolean).map(([, name, label, text]) => ({ name, label, rule: ruleOf(text) })).filter(({ rule }) => rule)
  const scraped = new Map(lines.filter((line) => line.startsWith('scraped=')).map((line) => line.slice('scraped='.length).split(' ')))
  const cached = lines.map((line) => /^cached=(\S+) (\S+) (\d+)$/.exec(line)).filter(Boolean).map(([, name, path, seconds]) => ({ name, path, seconds: Number(seconds) }))
  const answered = lines.map((line) => /^path=(\S+) (\S+) (\S+?)( strip)?( public)?$/.exec(line)).filter(Boolean).map(([, name, path, to, strip, open]) => ({ name, path, to, isStripped: Boolean(strip), isOpened: Boolean(open) }))
  const vouched = new Set(lines.filter((line) => line.startsWith('vouched=')).map((line) => line.slice('vouched='.length)))
  const audience = new Set(lines.filter((line) => line.startsWith('audience=')).map((line) => line.slice('audience='.length)))
  const before = new Map(lines.filter((line) => line.startsWith('before=')).map((line) => line.slice('before='.length).split(' ')))
  const after = new Map(lines.filter((line) => line.startsWith('after=')).map((line) => line.slice('after='.length).split(' ')))
  const proxied = new Map(lines.map((line) => /^proxy=(\S+) (\d+) (\d+)$/.exec(line)).filter(Boolean).map(([, name, body, seconds]) => [name, { body: Number(body), seconds: Number(seconds) }]))
  const moved = lines.map((line) => /^moved=(\S+) (\S+) (\S+) (permanent|temporary)$/.exec(line)).filter(Boolean).map(([, name, from, to, word]) => ({ name, from, to, isPermanent: word === 'permanent' }))
  const headers = lines.map((line) => /^header=(\S+) (\S+) (.+)$/.exec(line)).filter(Boolean).map(([, name, header, value]) => ({ name, header, value }))
  const pushed = new Map(lines.filter((line) => line.startsWith('push=')).map((line) => line.slice('push='.length).split(' ')))
  const keys = lines.map((line) => /^key=(\S+) (\S+) (\S+)$/.exec(line)).filter(Boolean).map(([, name, label, kind]) => ({ name, label, kind }))
  const forges = new Map(lines.map((line) => /^forge=(\S+) (\S+) (known|trusted|seen|unseen)(?: (\S+ \S+))?$/.exec(line)).filter(Boolean).map(([, name, host, state, key = null]) => [name, { host, state, key }]))
  const readers = new Map(lines.map((line) => /^reader=(\S+) (none|awaited|\S+ \S+)$/.exec(line)).filter(Boolean).filter(([, name]) => forges.has(name)).map(([, name, key]) => [name, { key: key.includes(' ') ? key : null, isNone: key === 'none', forge: forges.get(name) }]))
  const recipes = new Map(lines.filter((line) => line.startsWith('recipe=')).map((line) => line.slice('recipe='.length).split(' ')).map(([name, ...given]) => [name, Object.fromEntries(given.map((one) => one.split('=')))]))
  const labels = new Map(lines.filter((line) => line.startsWith('labels=')).map((line) => line.slice('labels='.length).split(' ')).filter(([name, all]) => name && all).map(([name, all]) => [name, all.split(',')]))
  const guarded = new Set(lines.filter((line) => line.startsWith('protected=')).map((line) => line.slice('protected='.length)))
  const hooks = lines.filter((line) => line.startsWith('hook=')).map((line) => line.slice('hook='.length).split(' ')).map(([name, label]) => ({ name, label }))
  const borrowed = lines.map((line) => /^borrowed=(\S+) (\S+) (\S+)$/.exec(line)).filter(Boolean).map(([, name, owner, names]) => ({ name, owner, names: names.split(',').map((one) => one.split('=')).map(([from, to]) => ({ from, to })) }))
  const mounted = lines.filter((line) => line.startsWith('mounted=')).map((line) => line.slice('mounted='.length).split(' ')).map(([name, owner, folder]) => ({ name, owner, folder }))
  const attached = new Map(lines.filter((line) => line.startsWith('attached=')).map((line) => line.slice('attached='.length).split(' ')))
  const sleeping = new Map(lines.filter((line) => line.startsWith('sleep=')).map((line) => line.slice('sleep='.length).split(' ')))
  const closed = new Map(lines.filter((line) => line.startsWith('maintenance=')).map((line) => /^(\S+) ?(.*)$/.exec(line.slice('maintenance='.length))).filter(Boolean).map(([, name, notice]) => [name, notice]))
  const limits = new Map(lines.filter((line) => line.startsWith('limit=')).map((line) => line.slice('limit='.length).split(' ')).map(([name, rate]) => [name, quantity(rate)]))
  const refused = lines.filter((line) => line.startsWith('refused=')).map((line) => line.slice('refused='.length).split(' ')).map(([name, address]) => ({ name, address }))
  const redirects = lines.filter((line) => line.startsWith('redirect=')).map((line) => line.slice('redirect='.length).split(' ')).map(([name, address]) => ({ name, address }))
  const isBrick = (item) => item.kind === 'brick'
  const isGroup = (item) => item.kind === 'group'
  const isPage = (item) => item.kind === 'status'
  const isWatch = (item) => item.kind === 'watch'
  const quiet = (lines.find((line) => line.startsWith('quiet=')) ?? '').slice('quiet='.length).split(',').filter((rule) => USUAL_ALERTS.includes(rule))
  const isSignal = (item) => item.kind === 'signal'
  const isPortal = (item) => item.kind === 'portal'
  const isLink = (item) => item.kind === 'link'
  const addressed = (kind) => lines.map((line) => new RegExp(`^${kind}=(\\S+) (\\S+)$`).exec(line)).filter(Boolean).map(([, name, address]) => ({ name, address }))
  const watched = addressed('watch')
  const links = addressed('link')
  const isUnit = (item) => item.kind === 'unit'
  const admitted = new Map(addressed('admitted').map(({ name, address }) => [name, address]))
  const isDevice = (item) => item.kind === 'device' || item.kind === 'relay' || item.kind === 'uplink' || item.kind === 'mesh'
  const relayed = lines.map((line) => /^relayed=(\S+) (\S+) (\S+) (https?)$/.exec(line)).filter(Boolean).map(([, name, domain, device, how]) => ({ name, domain, device, how }))
  const uplink = items.find((item) => item.kind === 'uplink')?.name ?? null
  const mesh = {
    address: lines.find((line) => line.startsWith('meshed='))?.slice('meshed='.length) ?? null,
    peers: addressed('peer'),
    served: lines.map((line) => /^served=(\S+) (\d+) (\S+)$/.exec(line)).filter(Boolean).map(([, name, port, hosts]) => ({ name, port: Number(port), hosts: hosts.split(',') })),
    reached: lines.map((line) => /^reached=(\S+) (\S+) (\S+) (\S+) (\d+)$/.exec(line)).filter(Boolean).map(([, name, variable, service, host, port]) => ({ name, variable, service, host, port: Number(port) })),
  }
  const numbered = new Map(addressed('numbered').map(({ name, address }) => [name, quantity(address)]))
  const signals = items.filter(isSignal).map(({ name }) => name)
  const portals = items.filter(isPortal).map(({ name }) => name)
  const shown = lines.filter((line) => line.startsWith('shown=')).map((line) => line.slice('shown='.length).split(' '))
  const statusPages = items.filter(isPage).map(({ name }) => ({ name, applications: shown.filter(([page]) => page === name).map(([, application]) => application) }))
  return { items: items.filter((item) => !isBrick(item) && !isGroup(item) && !isPage(item) && !isWatch(item) && !isUnit(item) && !isDevice(item) && !isSignal(item) && !isPortal(item) && !isLink(item)), mesh, labels, guarded, borrowed, watched, signals, quiet, portals, links, statusPages, moved, bricks: new Map(items.filter(isBrick).map((item) => [item.name, item.tool])), routes, unrouted, joined, among, followed, previewed, staged, kept, resized, copied, schedules, measured, audience, before, after, proxied, headers, pushed, keys, readers, recipes, hooks, attached, mounted, vouched, cached, answered, connected, scraped, ruled, indicated, relayed, uplink, numbered, admitted, sleeping, closed, limits, refused, redirects, status }
}

export function openPorts(output) {
  return (output ?? '')
    .split('\n')
    .filter((line) => /^\d/.test(line))
    .map((line) => ({ port: Number.parseInt(line, 10), everywhere: line.endsWith('all addresses') }))
}

// Another proxy on the web ports: in the way, or beside this one.
export function otherProxy(output) {
  const words = (output ?? '').split('\n').map((line) => line.split(' '))
  const holders = words.filter(([kind, , name]) => kind === 'held' && name && name !== 'nginx').map(([, port, name]) => ({ port: Number.parseInt(port, 10), name }))
  const former = words.find(([kind, place]) => kind === 'former' && place)?.[1] ?? null
  return holders.length || former ? { holders, former } : null
}

export function release(output) {
  const current = /current=([0-9a-f]+)/.exec(output ?? '')?.[1] ?? null
  const previous = /previous=([0-9a-f]+)/.exec(output ?? '')?.[1] ?? null
  return { current, previous }
}

export function loadPercent(inventory) {
  const load = Number.parseFloat(inventory.load)
  const cores = Number(inventory.cpus)
  if (!(load >= 0) || !(cores > 0)) return null
  return Math.min(PERCENT, Math.round((load / cores) * PERCENT))
}

export function sample(agents, at) {
  const online = agents.filter((agent) => agent.online)
  const mean = (values) => {
    const known = values.filter((value) => value !== null)
    return known.length ? Math.round(known.reduce((sum, value) => sum + value, 0) / known.length) : null
  }
  return {
    at,
    load: mean(online.map((agent) => loadPercent(agent.inventory))),
    memory: mean(online.map((agent) => memoryUsed(agent.inventory))),
  }
}

const crashedUnits = (agent) => (agent.inventory?.failed_units ?? 'none').split('+')

function stateOf(agent, unit, reading, jobs) {
  if (!agent.online) return 'offline'
  if (unit && crashedUnits(agent).includes(unit)) return 'failed'
  if (!reading) return 'unmeasured'
  const changedSince = jobs.some(
    (job) =>
      job.agent === agent.agent &&
      job.id > reading.id &&
      job.state === 'succeeded' &&
      ['start', 'stop', 'restart'].some((verb) => job.action === `${verb} ${unit}`),
  )
  if (changedSince) return 'unmeasured'
  const active = pairs(reading.output).ActiveState
  if (active === 'active') return 'online'
  if (active === 'failed') return 'failed'
  return active === 'inactive' ? 'stopped' : 'unmeasured'
}

const quantity = (text) => (/^\d+$/.test(text ?? '') ? Number(text) : null)

// Alone, or first of what was asked together.
const creating = (action, name) => action.split(' + ').find((one) => {
  const [verb, , named] = one.split(' ')
  return verb === 'create' && named === name
})

export function creation(jobs, agent, name) {
  const job = newestFirst(jobs).find((one) => one.agent === agent && one.state === 'succeeded' && creating(one.action, name))
  if (!job) return null
  const [, kind, , source = null, branch = null, ...options] = creating(job.action, name).split(' ')
  if (kind === 'image') return { kind, image: source, source: null, branch: null, database: false, cache: false }
  if (kind === 'database') return { kind, engine: source ?? 'postgresql', source: null, branch: null, database: true, cache: false }
  return { kind, source: source && sourceOf(source), branch, database: options.includes('database'), cache: options.includes('cache') }
}

// Stopped for want of visitors, and not by someone.
const isAsleep = (row, inspected, sleeping) => sleeping.has(row.name) && pairs(inspected?.output).ActiveState === 'inactive'

// `git@host:owner/name` says the same as `ssh://git@host/owner/name`.
export const sourceOf = (text) => text.replace(/^git@([^:/]+):/, 'ssh://git@$1/')

// The page of a repository, whichever way it is read.
export const repositoryPage = (source) => source.replace(/^ssh:\/\/git@([^:/]+)(:\d+)?\//, 'https://$1/').replace(/(\.git)?\/?$/, '')

// Where a forge takes the keys that only read one repository.
export function deployKeys(source) {
  const address = repositoryPage(source)
  const { hostname } = new URL(address)
  if (hostname === 'github.com') return `${address}/settings/keys/new`
  return hostname.includes('gitlab') ? `${address}/-/settings/repository` : `${address}/settings/keys`
}

// As forges print it, to be compared by eye.
export async function fingerprint(key) {
  const bytes = Uint8Array.from(atob(key.split(' ')[1]), (one) => one.charCodeAt(0))
  const digest = await crypto.subtle.digest('SHA-256', bytes)
  return `SHA256:${btoa(String.fromCharCode(...new Uint8Array(digest))).replace(/=+$/, '')}`
}

// Where a forge lists the webhooks of a repository.
export function webhookSettings(source) {
  const address = repositoryPage(source)
  const { hostname } = new URL(address)
  if (hostname === 'github.com') return `${address}/settings/hooks/new`
  return hostname.includes('gitlab') ? `${address}/-/hooks` : `${address}/settings/hooks`
}

// What may be said of a build, for each kind of application.
export const RECIPES = {
  site: ['folder', 'script', 'result', 'node', 'watch'],
  node: ['folder', 'script', 'start', 'node', 'watch'],
  dockerfile: ['folder', 'watch'],
  compose: ['folder', 'watch'],
}
const IN_REPOSITORY = /^(?!-)[\w.-]+(\/(?!-)[\w.-]+)*$/
const isInside = (text) => text.length <= 200 && IN_REPOSITORY.test(text) && !text.split('/').some((part) => part === '.' || part === '..')
const isCommand = (text) => /^[A-Za-z0-9][\w:.-]{0,59}$/.test(text)
const SETTINGS = { folder: isInside, result: isInside, script: isCommand, start: isCommand, node: (text) => ['22', '24', '26'].includes(text), watch: (text) => text.split(',').every(isInside) }

// The settings as they are sent, or null when one is not acceptable.
export function recipe(values) {
  const given = Object.entries(values)
    .map(([name, value]) => [name, name === 'watch' ? value.split(/[\s,]+/).filter(Boolean).join(',') : value])
    .filter(([, value]) => value)
  if (!given.every(([name, value]) => SETTINGS[name](value))) return null
  return given.map(([name, value]) => `${name}=${value}`).join(' ') || 'usual'
}

export function services({ agents, jobs, readings, tiles }) {
  const rows = []
  const links = new Map(serviceTiles(tiles).map((tile) => [tile.name.toLowerCase(), tile]))
  for (const agent of agents) {
    const read = (action) => readings.get(readingKey(agent.agent, action)) ?? null
    const can = capabilities(read('capabilities')?.output)
    const found = new Map()
    const at = (name) => {
      if (!found.has(name)) found.set(name, { name, unit: null, kind: 'service', managed: false, readable: false, application: false, declared: false })
      return found.get(name)
    }
    for (const unit of can.services) Object.assign(at(shortName(unit)), { unit, readable: true })
    for (const unit of can.managed) Object.assign(at(shortName(unit)), { unit, managed: true })
    for (const name of can.applications) Object.assign(at(name), { kind: 'site', application: true })
    const { items, sleeping } = declared(read('declared')?.output)
    for (const item of items) Object.assign(at(item.name), { kind: item.kind, declared: true })
    for (const row of found.values()) {
      const inspected = row.unit ? read(`inspect ${row.unit}`) : null
      const facts = pairs(inspected?.output)
      // The job that created it may be too old, or the change made elsewhere: the host still says what it is.
      const made = creation(jobs, agent.agent, row.name) ?? (row.declared ? { kind: row.kind, source: null, branch: null, database: null, cache: null } : null)
      rows.push({
        ...row,
        agent: agent.agent,
        project: agent.place?.project ?? null,
        environment: agent.place?.environment ?? null,
        state: isAsleep(row, inspected, sleeping) ? 'asleep' : stateOf(agent, row.unit, inspected, jobs),
        memory: quantity(facts.MemoryCurrent),
        restarts: quantity(facts.NRestarts),
        release: release(read(`status ${row.name}`)?.output),
        url: links.get(row.name.toLowerCase())?.url ?? null,
        made,
      })
    }
  }
  return rows
}

// The identifier is what everything else names; the title is only for reading.
export const titled = (rows, named) =>
  rows.map((row) => {
    const one = named.find(({ kind, agent, service }) => kind === 'service' && agent === row.agent && service === row.name)
    return { ...row, title: one?.name ?? row.name, tags: one?.tags ?? [], isNamed: one !== undefined }
  })

const MOST_TAGS = 12
const TAG = /^[a-z0-9-]{1,40}$/
export function tagsOf(text) {
  const tags = [...new Set(text.toLowerCase().split(/[\s,]+/).filter(Boolean))]
  return tags.length <= MOST_TAGS && tags.every((tag) => TAG.test(tag)) ? tags : null
}

// What the controller answers when nothing was created for want of room.
export function overQuota(reason) {
  const match = /^over the quota of (.+), limited to (\d+)$/.exec(reason ?? '')
  return match ? { place: match[1], most: match[2] } : null
}

export function projects({ agents, rows, tiles, named = [] }) {
  const groups = new Map()
  const at = (name) => {
    if (!groups.has(name)) {
      const places = named.filter((one) => one.project === name && one.kind !== 'service')
      const whole = places.find((one) => one.kind === 'project')
      groups.set(name, { name, title: whole?.name ?? name, tags: [...new Set(places.flatMap((one) => one.tags))], places, environments: [], services: [], links: [] })
    }
    return groups.get(name)
  }
  for (const agent of agents) {
    if (!agent.place) continue
    const group = at(agent.place.project)
    if (!group.environments.includes(agent.place.environment)) group.environments.push(agent.place.environment)
  }
  for (const row of rows) if (row.project) at(row.project).services.push(row)
  const known = new Set(rows.map((row) => row.name.toLowerCase()))
  for (const tile of serviceTiles(tiles)) if (tile.project && !known.has(tile.name.toLowerCase())) at(tile.project).links.push(tile)
  return [...groups.values()].sort((a, b) => a.name.localeCompare(b.name))
}

export function changes(jobs, audit) {
  const dates = new Map(audit.map((entry) => [entry.reference, entry.at]))
  return newestFirst(jobs)
    .filter((job) => CHANGES.includes(job.action.split(' ')[0]) && !READINGS.includes(job.action))
    .map((job) => {
      const words = job.action.split(' ')
      const name = words[0] === 'create' ? words[2] : words[1]
      return { id: job.id, agent: job.agent, verb: words[0], name: shortName(name ?? ''), state: job.state, at: dates.get(job.key) ?? null }
    })
}

export function reaches(rule, row, agent) {
  const place = agent?.place
  if (!place || rule.organisation !== place.organisation) return false
  const wanted = { project: place.project, environment: place.environment, host: agent.agent, resource: row.unit ?? row.name }
  return Object.entries(wanted).every(([part, value]) => !rule[part] || rule[part] === value || (part === 'resource' && rule[part] === row.name))
}

const NAME = /^[a-z][a-z0-9-]{0,18}$/
export const isName = (text) => NAME.test(text)
const BRANCH = /^[A-Za-z0-9._][A-Za-z0-9._/-]{0,99}$/
const SOURCE = /^(https:\/\/[A-Za-z0-9._-]+\/|ssh:\/\/git@[a-z0-9][a-z0-9.-]*(:[1-9]\d{0,4})?\/)[A-Za-z0-9._-]+\/[A-Za-z0-9._/-]+$/
const SOURCE_MAX = 200
export const PUSHED = 'push'

const IMAGE = /^[a-z0-9][a-z0-9.-]*(\/[a-z0-9][a-z0-9._-]*)+:[A-Za-z0-9_][A-Za-z0-9._-]*$/
const IMAGE_MAX = 200
const PORT = /^[1-9]\d{0,4}$/
const PORT_MAX = 65535
const ENTRY = /^[a-z0-9][a-z0-9_-]{0,62}$/
const FOLDER = /^(\/[A-Za-z0-9._-]+)+$/
const FOLDER_MAX = 100

function containerProblem({ innerPort, dataPath }) {
  if (!PORT.test(innerPort) || Number(innerPort) > PORT_MAX) return 'badPort'
  if (dataPath && (!FOLDER.test(dataPath) || dataPath.includes('..') || dataPath.length > FOLDER_MAX)) return 'badDataPath'
  return null
}

function imageProblem(values) {
  const { imageName } = values
  const image = fullImage(imageName)
  if (!imageName || !IMAGE.test(image) || image.includes('..') || image.length > IMAGE_MAX) return 'badImage'
  return containerProblem(values)
}

export function wizardProblem(step, values) {
  if (step === 0 && values.kind === 'image') return imageProblem(values)
  if (step === 0 && values.kind !== 'database') {
    if (values.source !== PUSHED && (!SOURCE.test(sourceOf(values.source)) || values.source.includes('..') || values.source.length > SOURCE_MAX)) return 'badSource'
    if (!BRANCH.test(values.branch || 'main') || values.branch.includes('..')) return 'badBranch'
    if (values.kind === 'compose' && !ENTRY.test(values.entry)) return 'badEntry'
    if (values.kind === 'compose') return containerProblem({ innerPort: values.innerPort })
    if (values.kind === 'dockerfile') return containerProblem(values)
  }
  if (step === 1 && !NAME.test(values.name)) return 'badName'
  if (step === 2 && !values.agent) return 'noHost'
  if (step === 2 && values.isAsked && !values.access) return 'chooseAccess'
  if (step === 2 && values.isAsked && values.access === 'reach_public' && !isDomain(values.address)) return 'badAddress'
  return null
}

export function measures(agent, output) {
  const can = capabilities(output)
  const units = [...new Set(can.services)]
  return [...units.map((unit) => `inspect ${unit}`), ...can.applications.map((name) => `status ${name}`), ...can.scanned.map((name) => `vulnerabilities ${name}`), ...can.explained.map((name) => `explanation ${name}`), ...can.built.map((name) => `builds ${name}`), ...can.followed.map((name) => `visits ${name}`), ...(can.isProbed ? ['probes'] : []), ...(can.hasSignin ? ['signin'] : []), ...(can.isMeasured ? ['metrics'] : []), ...(can.isCounted ? ['requests'] : []), ...(can.isTimed ? ['speed'] : []), ...(can.isCertified ? ['certificates'] : []), ...(can.isAudited ? ['audit'] : []), ...(can.hasDisks ? ['disks'] : []), ...(can.hasSpace ? ['space'] : []), ...(can.hasSilences ? ['silences'] : []), ...(can.hasDevices ? ['devices'] : []), ...(can.hasUplink ? ['uplink'] : []), ...(can.hasMesh ? ['mesh'] : []), ...can.nas.map((name) => `nas ${name}`), ...(can.hasDomains ? ['domains'] : []), ...(can.hasFound ? ['found'] : []), ...(can.hasSignals ? ['signals'] : []), ...(can.changes.includes('mount') ? ['units'] : []), ...(can.hasAccounts ? ['accounts'] : []), ...(can.hasSupport ? ['support'] : []), ...(can.hasSystem ? ['system'] : []), ...(can.hasGenerations ? ['generations'] : []), ...(can.hasScripts ? ['scripts'] : []), ...(can.hasEvents ? ['events'] : []), ...(can.hasFirewall ? ['firewall'] : []), ...(can.isSaved ? ['backups'] : []), ...(can.isLending ? ['databases'] : []), ...(can.isPointing ? ['dns'] : []), ...(can.hasVariables ? ['variables'] : []), ...(can.hasGuard ? ['blocked'] : []), ...(can.hasUpdates ? ['updates'] : []), ...(can.hasPreviews ? ['previews'] : []), ...(can.hasStages ? ['stages'] : []), ...(can.hasPages ? ['pages'] : []), ...(can.hasCopies ? ['copies'] : [])].map((action) => ({ agent, action }))
}

const SEVERITIES = ['critical', 'high', 'medium', 'low']
export const URGENCIES = ['now', 'soon', 'plan', 'watch']
const URGENCY_OF = {
  public: { exploited: 'now', critical: 'now', high: 'soon', medium: 'plan' },
  private: { exploited: 'soon', critical: 'plan', high: 'plan' },
  none: { exploited: 'plan', critical: 'plan' },
}

export function report(output) {
  const lines = (output ?? '').split('\n').filter(Boolean)
  const facts = pairs(lines.filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  const known = (value) => (value && value !== '-' ? value : null)
  const items = lines
    .map((line) => line.split(' '))
    .filter((words) => words.length === 7)
    .map(([id, severity, score, exploited, name, version, fixed]) => ({
      id,
      severity,
      score: known(score),
      isExploited: exploited === 'exploited',
      package: name,
      version: known(version),
      fixed: known(fixed),
    }))
  return {
    scanned: quantity(facts.scanned),
    database: facts.database ?? null,
    hidesExploited: facts.tool === 'trivy',
    exposure: Object.hasOwn(URGENCY_OF, facts.exposure ?? '') ? facts.exposure : 'unknown',
    total: quantity(facts.total) ?? items.length,
    fixable: quantity(facts.fixable),
    isWhole: items.length >= (quantity(facts.total) ?? 0),
    items,
  }
}

// An access nobody described counts as public: the doubt never hides a risk.
export function urgency({ severity, isExploited }, exposure) {
  const levels = URGENCY_OF[exposure] ?? URGENCY_OF.public
  return (isExploited && levels.exploited) || levels[severity] || 'watch'
}

// Without a fix, updating changes nothing: only what cannot wait asks for more.
export const isActionable = ({ fixed, urgency: level }) => fixed !== null || level === 'now'

const WEEK = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun']
const REASON = /^[\p{L}\p{N} \-_.,'()/:]+$/u
const MOST_REASON = 80
const SPAN = /^((?:[01]\d|2[0-3]):[0-5]\d)-((?:[01]\d|2[0-3]):[0-5]\d)$/

export const isReason = (text) => text.trim() !== '' && new TextEncoder().encode(text).length <= MOST_REASON && REASON.test(text)

export function isSpan(text) {
  const [, from, to] = SPAN.exec(text) ?? []
  return Boolean(from) && from !== to
}

// What is not told for now: one line by silence, its reason last.
export function silences(output, now) {
  const once = [...(output ?? '').matchAll(/^until (\S+) (\d+) (.+)$/gm)].map(([, name, end, reason]) => ({ name, end: Number(end), reason })).filter(({ end }) => end > now)
  const weekly = [...(output ?? '').matchAll(/^each (\S+) (\S+) (\S+) (\S+) (.+)$/gm)].map(([, name, days, span, zone, reason]) => ({ name, days: days.split(',').filter((day) => WEEK.includes(day)), span, zone, reason }))
  return [...once, ...weekly]
}

const UNIT = /^[A-Za-z0-9][A-Za-z0-9_.@:-]{0,119}$/
const UNIT_STATES = { active: 'online', reloading: 'online', failed: 'failed', inactive: 'unitStopped', absent: 'unitAbsent' }

// A service of systemd, without its ending.
export const isUnit = (text) => UNIT.test(text) && !text.endsWith('.service')

// Services of the host that are only looked at.
export function units(output) {
  return [...(output ?? '').matchAll(/^([a-z][a-z0-9-]*) (\S+) (\S+) (\d+|-)$/gm)].map(([, name, unit, state, since]) => ({ name, unit, state: UNIT_STATES[state] ?? 'unmeasured', since: quantity(since) }))
}

// Tasks that run elsewhere, with the last time each called and when it is due.
export function signals(output, now) {
  const address = pairs((output ?? '').split('\n')[0]).address ?? null
  const items = [...(output ?? '').matchAll(/^signal (\S+) (\d+) (\d+|-) (ok|failed) (\d+)$/gm)].map(([, name, seconds, last, state, due]) => {
    const isLate = Number(due) <= now
    const heard = last === '-' ? 'signalWaiting' : 'signalHeard'
    return { name, seconds: Number(seconds), last: quantity(last), due: Number(due), state: state === 'failed' ? 'failed' : isLate ? 'signalLate' : heard }
  })
  return { address, items }
}

const MOST_CALLED = 200
const MACHINE = '(?:[a-z0-9](?:[a-z0-9-]*[a-z0-9])?\\.)+[a-z0-9-]*[a-z0-9]'
const CALLED = new RegExp(`^(?:https?://${MACHINE}(?::\\d{1,5})?(?:/[\\w~%.-]+)*/?|tcp://${MACHINE}:\\d{1,5})$`)

// A page or a port of another machine, which a host may be asked to call.
export const isCalled = (text) => text.length <= MOST_CALLED && CALLED.test(text)

// The host notes them every minute: an older one says nothing of the present.
const PROBE_SECONDS = 180

export function probes(output, now) {
  const lines = (output ?? '').split('\n').filter(Boolean)
  const facts = pairs(lines.filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  const at = quantity(facts.at)
  const isFresh = at !== null && now - at <= PROBE_SECONDS
  const ending = new Set(lines.filter((line) => line.startsWith('expiring=')).map((line) => line.slice('expiring='.length)))
  const items = lines
    .map((line) => line.split(' '))
    .filter((words) => words.length === 5)
    .map(([name, state, latency, share, count]) => ({ name, state: isFresh && (state === 'up' || state === 'down') ? state : 'unknown', latency: quantity(latency), share: quantity(share), count: quantity(count), isEnding: isFresh && ending.has(name) }))
  return { tool: facts.tool ?? null, at, isCut: isFresh && facts.cut === 'yes', items }
}

const COMPONENT = /^[A-Za-z0-9._/@+-]{2,64}$/

// Which applications hold a component whose name holds this text, or nothing.
export const usesAction = (text) => (COMPONENT.test((text ?? '').trim()) ? `uses ${text.trim()}` : null)

export function components(output) {
  const lines = (output ?? '').split('\n')
  const items = lines.map((line) => line.split(' ')).filter((words) => words.length === 4).map(([application, name, version, kind]) => ({ application, name, version: version === '-' ? null : version, kind: kind === '-' ? null : kind }))
  return { total: quantity(pairs(lines[0]).total) ?? items.length, items }
}

const WORD = /^[A-Za-z0-9._:/@=-]{1,64}$/
const MOST_WORDS = 6

// What may be looked for in the kept journals, or nothing.
export function searchAction(unit, text) {
  const words = (text ?? '').trim().split(/\s+/)
  return words.length <= MOST_WORDS && words.every((word) => WORD.test(word)) ? `find ${unit} ${words.join(' ')}` : null
}

const MOVED = /^(?:\/(?!\.{1,2}(?:\/|$))[A-Za-z0-9._~%-]+)+(?:\/\*)?$/
const ARRIVAL = /^(?:https:\/\/[a-z0-9.-]+\.[a-z0-9-]+)?(?:\/(?!\.{1,2}(?:\/|$))[A-Za-z0-9._~%-]+)*(?:\/|\/\*)?$/
const OWN_PATHS = /^\/(?:hooks|_nidril|\.well-known|oauth2)(?:\/|$)/

// What is below a path is kept only when all of it is sent.
export const isMove = (from, to) => MOVED.test(from) && !OWN_PATHS.test(from) && to !== '' && ARRIVAL.test(to) && (from.endsWith('/*') || !to.endsWith('/*'))

// A path that another application answers, with all there is below it.
export const isAnswered = (path) => path.length <= 100 && /^(?:\/(?!\.{1,2}(?:\/|$))[A-Za-z0-9._~-]+){1,4}$/.test(path) && !OWN_PATHS.test(path)

const MOST_CACHED_SECONDS = 2592000
export const isCached = (path, seconds) => MOVED.test(path) && !OWN_PATHS.test(path) && /^[1-9][0-9]{0,6}$/.test(seconds) && Number(seconds) <= MOST_CACHED_SECONDS

const MOST_REQUESTS = 100000
export const isRate = (text) => /^[1-9][0-9]{0,5}$/.test(text) && Number(text) <= MOST_REQUESTS
// Only the shape: the host reads the address itself, and says no if it is not one.
export const isVisitor = (text) => /^[0-9a-f.:]{2,45}(\/[1-9][0-9]{0,2})?$/.test(text)

const JOINS = ['signin', 'own', 'none']

// What is not understood is told as not joined, never as protected.
export function signin(output) {
  const lines = (output ?? '').split('\n').filter(Boolean)
  const values = pairs(lines.filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  const items = lines
    .filter((line) => !/^[a-z]+=/.test(line))
    .map((line) => line.split(' '))
    .map(([name, join]) => ({ name, join: JOINS.includes(join) ? join : 'none' }))
  return { tool: values.tool ?? null, address: /^https:\/\/[a-z0-9.-]+$/.test(values.address ?? '') ? values.address : null, items }
}

const VERSION_STATES = ['current', 'newer', 'unknown']
const NIGHT_ENDS = ['ok', 'backup', 'refused']

// What could not be read is not told as up to date.
export function updates(output) {
  const words = (output ?? '').split('\n').filter((line) => line && !/^[a-z]+=/.test(line)).map((line) => line.split(' '))
  const nights = new Map(words.filter(([kind, , end]) => kind === 'night' && NIGHT_ENDS.includes(end)).map(([, name, end, at]) => [name, { end, at: quantity(at) }]))
  return words.filter(([, state, ...rest]) => VERSION_STATES.includes(state) && rest.length === 1).map(([name, state, since]) => ({ name, state, since: quantity(since), night: nights.get(name) ?? null }))
}

const PREVIEW_URL = /^https?:\/\/[a-z0-9-]+(\.[a-z0-9-]+)+$/

const FITNESS = ['ready', 'moved', 'online', 'apart', 'variables', 'settings']
const SHA256 = /^[0-9a-f]{64}$/

// What each preview holds comes apart: a host that does not say it offers nothing to put online.
export function previews(output) {
  const lines = (output ?? '').split('\n').map((line) => line.split(' '))
  const isVersion = ([word, , , commit, digest, fitness, ...rest]) => word === 'version' && REVISION.test(commit ?? '') && SHA256.test(digest ?? '') && FITNESS.includes(fitness) && !rest.length
  const held = new Map(lines.filter(isVersion).map(([, name, branch, commit, digest, fitness]) => [`${name} ${branch}`, { commit, digest, fitness }]))
  return lines.filter(([name, branch, url, ...rest]) => name && branch && PREVIEW_URL.test(url ?? '') && !rest.length).map(([name, branch, url]) => ({ name, branch, url, held: held.get(`${name} ${branch}`) ?? null }))
}

const WHOLE = 100
const MOST_STEPS = 10
const ROLLOUT_STALE = 300
const HELD = ['silent', 'errors']
const REVISION = /^[0-9a-f]{40,64}$/

// Shares as the host takes them, or nothing when they do not grow up to everyone.
export function stepsOf(text) {
  const words = text.split(/[\s,;%]+/).filter(Boolean)
  const shares = words.map(Number)
  const isGrowing = shares.every((share, index) => Number.isInteger(share) && share > (shares[index - 1] ?? 0))
  const isWhole = shares.length > 1 && shares.length <= MOST_STEPS && shares.at(-1) === WHOLE
  return isGrowing && isWhole ? shares.join(',') : null
}

function side(text) {
  const [requests, errors, median, slowest] = (text ?? '').split(',').map(quantity)
  return [requests, errors, median, slowest].includes(null) || slowest === undefined ? null : { requests, errors, median, slowest }
}

// A rollout its publisher stopped telling about is not shown as if it were known.
export function rollouts(output, now) {
  return (output ?? '').split('\n').filter(Boolean).map((line) => {
    const [name, ...words] = line.split(' ')
    const values = pairs(words.join('\n'))
    const at = quantity(values.at)
    const isRead = at !== null && now - at < ROLLOUT_STALE
    const share = quantity(values.share)
    const isOpen = isRead && values.state === 'open' && REVISION.test(values.release ?? '') && share !== null
    return {
      name,
      state: isOpen ? 'open' : isRead && values.state === 'idle' ? 'idle' : 'unread',
      release: isOpen ? values.release : null,
      previous: isOpen && REVISION.test(values.previous ?? '') ? values.previous : null,
      share: isOpen ? share : null,
      then: isOpen ? quantity(values.then) : null,
      since: isOpen ? quantity(values.since) : null,
      minutes: quantity(values.minutes),
      held: isOpen && HELD.includes(values.held) ? values.held : null,
      live: isOpen ? side(values.live) : null,
      next: isOpen ? side(values.next) : null,
    }
  })
}

// The release each application keeps for the pages it served, if any.
export function keptPages(output, now) {
  return (output ?? '').split('\n').filter(Boolean).map((line) => {
    const [name, ...words] = line.split(' ')
    const values = pairs(words.join('\n'))
    const at = quantity(values.at)
    const isRead = at !== null && now - at < ROLLOUT_STALE
    const isKept = isRead && values.state === 'kept' && REVISION.test(values.release ?? '')
    return {
      name,
      state: isKept ? 'kept' : isRead && values.state === 'idle' ? 'idle' : 'unread',
      release: isKept ? values.release : null,
      until: isKept ? quantity(values.until) : null,
      isGood: isKept && values.health === 'good',
    }
  })
}

const WIDTHS = { least: 16, most: 3840, count: 16 }
const QUALITIES = { least: 1, most: 100, count: 5 }
const MOST_ORIGINS = 8
const HOST = /^(?=.{1,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z](?:[a-z0-9-]{0,61}[a-z0-9])?$/

function numbersOf(text, { least, most, count }) {
  const numbers = [...new Set(text.split(/[\s,;]+/).filter(Boolean))].map(Number)
  const isRight = numbers.length > 0 && numbers.length <= count && numbers.every((one) => Number.isInteger(one) && one >= least && one <= most)
  return isRight ? [...new Set(numbers)].join(',') : null
}

// The images a service may make, as the host takes them, or nothing.
export function imageSizes(widths, qualities, origins) {
  const hosts = [...new Set(origins.toLowerCase().split(/[\s,;]+/).filter(Boolean).map((one) => one.replace(/^https:\/\//, '').replace(/\/$/, '')))]
  const words = [numbersOf(widths, WIDTHS), numbersOf(qualities, QUALITIES)]
  const areHosts = hosts.length <= MOST_ORIGINS && hosts.every((one) => HOST.test(one))
  return words.includes(null) || !areHosts ? null : [...words, ...hosts].join(' ')
}

const MOST_PAGES = 20
const LONGEST_PAGE = 200
const PAGE = /^\/$|^(?:\/(?!\.{1,2}(?:\/|$))[A-Za-z0-9._~-]+)+$/
const OF_THE_HOST = /^\/(?:_nidril|hooks|oauth2)(?:\/|$)/

// The pages whose copies are kept, as the host takes them, or nothing.
export function pagePaths(text) {
  const paths = [...new Set(text.split(/[\s,;]+/).filter(Boolean).map((one) => one.replace(/(?<=.)\/$/, '')))]
  const isRight = paths.length > 0 && paths.length <= MOST_PAGES && paths.every((one) => one.length <= LONGEST_PAGE && PAGE.test(one) && !OF_THE_HOST.test(one))
  return isRight ? paths.join(' ') : null
}

const ASKED_PAGE = /^\/[!-"$-~]{0,899}$/
export const isAskedPage = (text, paths) => ASKED_PAGE.test(text) && paths.some((path) => {
  const page = text.split('?')[0]
  return page === path || (path !== '/' && page.startsWith(`${path}/`))
})

// How the copies of each application are doing. What was told long ago says nothing.
export function pageCopies(output, now) {
  return (output ?? '').split('\n').filter(Boolean).map((line) => {
    const [name, ...words] = line.split(' ')
    const values = pairs(words.join('\n'))
    const at = quantity(values.at)
    const isFresh = at !== null && now - at < ROLLOUT_STALE
    const state = isFresh && ['good', 'failing'].includes(values.state) ? values.state : 'unread'
    const failed = state === 'failing' ? { page: values.page ?? null, status: values.status ?? null, since: quantity(values.since), count: quantity(values.failing) } : null
    return { name, state, made: isFresh ? quantity(values.made) : null, failed }
  })
}

const ADDRESS = /^[0-9a-f.:]{2,45}$/

// Which addresses are refused. A tool that does not answer blocks nobody we know of.
export function blocked(output) {
  const lines = (output ?? '').split('\n').filter(Boolean)
  const values = pairs(lines.filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  const words = lines.map((line) => line.split(' '))
  return {
    tool: values.tool ?? null,
    isUp: values.state === 'up',
    never: names(values.never),
    watched: words.filter(([word, name]) => word === 'watch' && name).map(([, name]) => name),
    items: words.filter(([word, address, rule]) => word === 'blocked' && ADDRESS.test(address ?? '') && rule).map(([, address, rule, until]) => ({ address, rule, until: quantity(until) })),
  }
}

const MEASURED = ['cpu', 'memory', 'disk']

// Shares in percent: now, on average and at most over the last day.
export function metrics(output) {
  const lines = (output ?? '').split('\n').filter(Boolean)
  const values = pairs(lines.filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  const items = lines
    .map((line) => line.split(' '))
    .filter((words) => words.length === 4 && MEASURED.includes(words[0]))
    .map(([name, now, average, most]) => ({ name, now: quantity(now), average: quantity(average), most: quantity(most) }))
  return { tool: values.tool ?? null, at: quantity(values.at), items, loads: loads(lines), published: published(lines), rules: judged(lines) }
}

// The alerts on the measures of an application, as the host last judged them.
const JUDGED = ['ok', 'firing', 'unknown']
const judged = (lines) => lines
  .map((line) => line.split(' '))
  .filter((words) => words[0] === 'rule' && words.length === 5 && JUDGED.includes(words[3]))
  .map(([, name, label, state, value]) => ({ name, label, state, value: decimal(value) }))

// What each application says of itself, and whether it was taken.
const PUBLISHED = ['ok', 'over', 'silent', 'unknown']
const published = (lines) => lines
  .map((line) => line.split(' '))
  .filter((words) => words[0] === 'published' && words.length === 5 && PUBLISHED.includes(words[2]))
  .map(([, name, state, count, limit]) => ({ name, state, count: quantity(count), limit: quantity(limit) }))

// Any path of an application, but its first page.
export const isOwnPath = (text) => MOVED.test(text) && !text.endsWith('/*') && text !== '/'

const MEBIBYTE = 1024 * 1024
const LOAD_COUNTS = 6
const decimal = (text) => (/^\d+(\.\d+)?$/.test(text ?? '') ? Number(text) : null)
const bytes = (text) => (decimal(text) === null ? null : decimal(text) * MEBIBYTE)
// An hour without a measure stays without one.
const measuredHours = (text, read) => {
  const values = (text ?? '').split(',').map(read)
  return values.length === HOURS && values.some((value) => value !== null) ? values : null
}

// The share of the processor and the memory of each application.
function loads(lines) {
  const words = lines.map((line) => line.split(' '))
  const hoursOf = (name, kind) => words.find((line) => line[0] === 'hours' && line[1] === name && line[2] === kind)?.[3]
  return words
    .filter(([kind, , ...counts]) => kind === 'load' && counts.length === LOAD_COUNTS)
    .map(([, name, now, average, most, ...held]) => ({
      name,
      cpu: { now: decimal(now), average: decimal(average), most: decimal(most), hours: measuredHours(hoursOf(name, 'cpu'), decimal) },
      memory: { now: bytes(held[0]), average: bytes(held[1]), most: bytes(held[2]), hours: measuredHours(hoursOf(name, 'memory'), bytes) },
    }))
}

const HOURS = 24
const hourly = (text) => {
  const values = (text ?? '').split(',').map(quantity)
  return values.length === HOURS && !values.includes(null) ? values : null
}

// What visitors asked of each application over the last day, hour by hour up to now.
export function requests(output) {
  const words = (output ?? '').split('\n').map((line) => line.split(' '))
  const values = pairs(words.filter((line) => line.length === 1).map(([line]) => line).join('\n'))
  const of = (kind, name) => words.find((line) => line[0] === kind && line[1] === name)?.slice(2) ?? []
  const items = words
    .filter(([kind, , ...counts]) => kind === 'day' && counts.length === 7)
    .map(([, name, ...counts]) => {
      const [total, good, moved, refused, failed, bytes, late] = counts.map(quantity)
      const share = total ? Math.round((failed / total) * 1000) / 10 : null
      return { name, total, good, moved, refused, failed, bytes, late, share, hours: hourly(of('hours', name)[0]), errors: hourly(of('errors', name)[0]) }
    })
  return { at: quantity(values.at), since: quantity(values.since), items }
}

// Good up to the first, poor beyond the second. How much a page moved comes in thousandths.
const SPEED_MARKS = { main: [2500, 4000], gesture: [200, 500], moved: [100, 250] }
const WEEK_DAYS = 7

export function speedGrade(kind, value) {
  if (value === null) return null
  const [good, poor] = SPEED_MARKS[kind]
  if (value <= good) return 'good'
  return value <= poor ? 'fair' : 'poor'
}

// How fast the pages showed to three visitors in four over the last week.
export function speeds(output) {
  const words = (output ?? '').split('\n').map((line) => line.split(' '))
  return words
    .filter(([kind, , ...values]) => kind === 'week' && values.length === 4)
    .map(([, name, ...values]) => {
      const [visits, main, gesture, moved] = values.map(quantity)
      const days = (words.find(([kind, named]) => kind === 'days' && named === name)?.[2] ?? '').split(',').map(quantity)
      return { name, visits, main, gesture, moved, days: days.length === WEEK_DAYS ? days : null }
    })
}

const readable = (path) => {
  try {
    return decodeURIComponent(path)
  } catch {
    return path
  }
}

// The pages seen over the last week, and the sites that led there.
export function audience(output) {
  const words = (output ?? '').split('\n').map((line) => line.split(' '))
  const [, total, days] = words.find(([kind]) => kind === 'views') ?? []
  const of = (kind) => words.filter((line) => line[0] === kind && line.length === 3).map(([, count, name]) => ({ name: readable(name), count: quantity(count) }))
  return total === undefined ? null : { total: quantity(total), days: (days ?? '').split(',').map(quantity), pages: of('page'), sources: of('from') }
}

const RULE = /^(tcp|udp) (\d+(?:-\d+)?) (console|host)(?: (\S+))?$/

export function firewall(output) {
  const lines = (output ?? '').split('\n').filter(Boolean)
  const values = pairs(lines.filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  const rules = lines
    .map((line) => RULE.exec(line))
    .filter(Boolean)
    .map(([, protocol, port, from, network]) => ({ protocol, port, isFromConsole: from === 'console', network: network ?? null }))
  const trusted = lines.filter((line) => line.startsWith('trusted ')).map((line) => line.slice('trusted '.length))
  const isOpen = (port) => rules.some((rule) => rule.protocol === 'tcp' && rule.port === port && !rule.network)
  const isEnabled = values.enabled ? values.enabled === 'yes' : null
  return { isEnabled, rules, trusted, closed: names(values.openable).filter((port) => !isOpen(port)) }
}

const NEVER = 'never'
const END_SOON = 7
const MOST_END_DAYS = 3650
const DATE = /^\d{4}-\d{2}-\d{2}$/
const dayOf = (date) => Date.parse(`${date}T00:00:00Z`) / 1000 / DAY

// As the host reads it: good until the end of its last day, in UTC.
function endState({ until, every, since, isRevoked }, now) {
  const today = Math.floor(now / DAY)
  if (isRevoked) return 'revoked'
  if (until && dayOf(until) < today) return 'ended'
  if (until && dayOf(until) - today <= END_SOON) return 'ending'
  return every && dayOf(since) + every <= today ? 'due' : 'good'
}

const dateOf = (now) => new Date(now * 1000).toISOString().slice(0, 10)

// What is asked of the host for a last day and a number of days, or nothing.
export function endText({ until, every }, now) {
  const days = every === '' ? null : Number(every)
  const isDay = until === '' || (DATE.test(until) && Number.isFinite(dayOf(until)) && dayOf(until) >= Math.floor(now / DAY))
  const isCount = days === null || (Number.isInteger(days) && days >= 1 && days <= MOST_END_DAYS)
  return isDay && isCount ? `${until || NEVER} ${days ?? NEVER}` : null
}

// The names read on the host, then what was changed from here since.
export function variables(reading, agent, jobs, now = Date.now() / 1000) {
  if (!reading) return null
  const lines = reading.output.split('\n').filter(Boolean)
  const key = lines.find((line) => line.startsWith('key='))?.slice('key='.length) ?? null
  const words = lines.filter((line) => !line.startsWith('key=')).map((line) => line.split(' '))
  const applications = new Map(words.filter(([kind]) => kind === 'app' || kind === 'group').map(([, name]) => [name, new Set()]))
  const isGroup = new Set(words.filter(([kind]) => kind === 'group').map(([, name]) => name))
  const isApart = new Set(words.filter(([kind]) => kind === 'apart').map(([, name]) => name))
  const built = new Map(words.filter(([kind, , which]) => kind === 'build' && ['every', 'public'].includes(which)).map(([, name, which]) => [name, which]))
  const isKept = new Set(words.filter(([kind]) => kind === 'vault').map(([, name]) => name))
  for (const [kind, name, variable] of words) if (kind === 'set') applications.get(name)?.add(variable)
  const ends = new Map()
  const bound = (until, every) => ({ until: until === NEVER ? null : until, every: every === NEVER ? null : Number(every) })
  for (const [kind, name, variable, until, every, since, state] of words) if (kind === 'ends') ends.set(`${name} ${variable}`, { ...bound(until, every), since, isRevoked: state === 'revoked' })
  const isDated = lines.includes('dates=on')
  const replace = (at) => {
    const every = ends.get(at)?.every
    if (every) ends.set(at, { until: null, every, since: dateOf(now), isRevoked: false })
    else ends.delete(at)
  }
  const lentTo = (name) => words.filter(([kind, taker]) => kind === 'lent' && taker === name).map(([, , variable]) => variable)
  const outsideOf = (name) => {
    const [, , store, tool, state] = words.find(([kind, taker]) => kind === 'outside' && taker === name) ?? []
    return store ? { store, tool, isRead: state === 'read', names: words.filter(([kind, taker]) => kind === 'given' && taker === name).map(([, , variable]) => variable) } : null
  }
  const since = newestFirst(jobs.filter((job) => job.agent === agent && job.id > reading.id && job.state === 'succeeded')).reverse()
  for (const job of since) {
    const [verb, name, variable, until, every] = job.action.split(' ')
    const at = `${name} ${variable}`
    const before = ends.get(at) ?? { until: null, every: null, since: dateOf(now), isRevoked: false }
    if (verb === 'until') ends.set(at, { ...before, ...bound(until, every) })
    if (verb === 'revoke') ends.set(at, { ...before, isRevoked: true })
    if (verb === 'unset') ends.delete(at)
    if (verb === 'set' || verb === 'import') for (const one of (variable ?? '').split(',')) replace(`${name} ${one}`)
    if (verb === 'set') applications.get(name)?.add(variable)
    if (verb === 'import') for (const one of (variable ?? '').split(',')) applications.get(name)?.add(one)
    if (verb === 'unset') applications.get(name)?.delete(variable)
  }
  const groupsOf = (name) => words.filter(([kind, taker]) => kind === 'from' && taker === name).map(([, , group]) => group)
  // The last group given prevails, and its own variable over them all.
  const inheritedBy = (name, own) => {
    const given = new Map(groupsOf(name).flatMap((group) => [...(applications.get(group) ?? [])].map((variable) => [variable, group])))
    return [...given].filter(([variable]) => !own.has(variable)).map(([variable, group]) => ({ name: variable, group })).sort((a, b) => a.name.localeCompare(b.name))
  }
  const endsOf = (name, names) => Object.fromEntries([...names].map((one) => [one, ends.get(`${name} ${one}`)]).filter(([, end]) => end && (end.until || end.every || end.isRevoked)).map(([one, end]) => [one, { ...end, state: endState(end, now) }]))
  const listed = [...applications].map(([name, names]) => ({ name, ends: endsOf(name, names), isDated: isDated && !name.includes('@'), variables: [...names].sort(), isGroup: isGroup.has(name), isApart: isApart.has(name), isKept: isKept.has(name), built: built.get(name) ?? null, groups: groupsOf(name), inherited: inheritedBy(name, names), lent: lentTo(name), outside: outsideOf(name) }))
  return { key, applications: listed }
}

const KEPT = ['database', 'files', 'cold', 'controller']
const RESTORE_STATES = ['running', 'done', 'failed']
const TRIAL_ENDS = ['ok', 'unreadable', 'space', 'restore', 'database']
const LATE_HOURS = 26
const HOUR = 3600

export function backups(output, now) {
  if (!output) return null
  const lines = output.split('\n').filter(Boolean)
  const values = pairs(lines.filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  const words = lines.filter((line) => !/^[a-z]+=/.test(line)).map((line) => line.split(' '))
  const [end, at] = (values.trial ?? '').split(' ')
  const last = quantity(values.last)
  const missed = words.filter(([kind, , , met]) => kind === 'goal' && met === 'missed').map(([, name]) => name)
  const failed = quantity(values.failed)
  const since = (kind, name) => quantity(words.find((line) => line[0] === kind && line[1] === name)?.[2])
  const asked = words.find(([kind, , , state]) => kind === 'restore' && RESTORE_STATES.includes(state))
  const problem = () => {
    if (values.storage !== 'ok') return 'unreadable'
    if (failed !== null) return 'failed'
    if (last === null) return 'never'
    return now - last > LATE_HOURS * HOUR || missed.length ? 'late' : null
  }
  return {
    last,
    next: quantity(values.next),
    size: quantity(values.size),
    copies: quantity(values.copies),
    isElsewhere: values.place === 'elsewhere',
    isKeyKnown: isSaid(values.key),
    keyAt: quantity(values.key),
    trial: TRIAL_ENDS.includes(end) ? { isGood: end === 'ok', end, at: quantity(at) } : null,
    kept: words.filter(([kind, name]) => KEPT.includes(kind) && name).map(([kind, name]) => ({ kind, name })),
    missed,
    restorable: words.filter(([kind, name]) => kind === 'restorable' && name).map(([, name]) => ({ name, asideSince: since('aside', name) })),
    known: words.filter(([kind, id, at]) => kind === 'copy' && /^[0-9a-f]{8,64}$/.test(id) && quantity(at) !== null).map(([, id, at]) => ({ id, at: quantity(at) })).sort((a, b) => b.at - a.at),
    asked: asked ? { name: asked[1], what: asked[2], state: asked[3], at: quantity(asked[4]) } : null,
    problem: problem(),
  }
}

const ZONE_STATES = ['read', 'unset', 'unread']
const POINTED = ['right', 'missing', 'elsewhere', 'mail']
const records = (text) => (!text || text === '-' ? [] : text.split(',').map((one) => one.replace('=', ' ')))

// Where each address of a host points, and where it should, as its zone said last.
export function dns(output) {
  const words = (output ?? '').split('\n').map((line) => line.split(' '))
  return {
    zones: words.filter(([kind, , , state]) => kind === 'zone' && ZONE_STATES.includes(state)).map(([, name, provider, state, at]) => ({ name, provider, state, at: quantity(at) })),
    addresses: words.filter((line) => line[0] === 'address' && line.length === 9 && POINTED.includes(line[2])).map(([, name, state, mark, zone, from, now, want, back]) => ({ name, state, mark, zone, isWild: from === 'wild', now: records(now), want: records(want), canGoBack: back === 'back' })),
  }
}

const MODES = ['read', 'write']
const isSaid = (value) => value !== undefined

// Databases that may be opened or filled, who is let in, and what was done.
export function databases(output, now) {
  if (!output) return null
  const words = output.split('\n').map((line) => line.split(' '))
  const of = (kind) => words.filter(([first]) => first === kind).map((line) => line.slice(1))
  const open = of('open').filter(([, mode, , until]) => MODES.includes(mode) && quantity(until) > now)
  const [name, file, state, at, ...said] = of('load').find(([, , end]) => RESTORE_STATES.includes(end)) ?? []
  const done = [
    ...of('opened').map(([of, mode, at]) => ({ kind: 'opened', name: of, detail: mode, at: quantity(at) })),
    ...of('closed').map(([of, mode, at, why]) => ({ kind: why === 'expired' ? 'expired' : 'recalled', name: of, detail: mode, at: quantity(at) })),
    ...of('loaded').map(([of, at, from]) => ({ kind: 'loaded', name: of, detail: from, at: quantity(at) })),
  ]
  return {
    databases: of('database').filter((line) => line.length === 4 && line.every(isSaid)).map(([of, engine, user, own]) => {
      const guest = open.find(([one]) => one === of)
      return { name: of, engine, user, own, open: guest ? { mode: guest[1], until: quantity(guest[3]) } : null }
    }),
    dumps: of('dump').map(([of, size, at]) => ({ name: of, size: quantity(size), at: quantity(at) })).sort((a, b) => b.at - a.at),
    load: name ? { name, file, state, at: quantity(at), said: said.join(' ') } : null,
    done: done.filter((one) => one.at !== null).sort((a, b) => b.at - a.at),
  }
}

const DAY = 86400
const CERTIFICATE_STATES = ['valid', 'expired', 'untrusted', 'absent']
export const RENEWAL_DAYS = 14

// The public part of the authority of a host, when it has one of its own.
export const authority = (output) => /^authority ([A-Za-z0-9+/]+={0,2})$/m.exec(output ?? '')?.[1] ?? null

export function certificates(output, now) {
  return (output ?? '')
    .split('\n')
    .map((line) => line.split(' '))
    .filter(([name, state, end]) => isDomain(name) && CERTIFICATE_STATES.includes(state) && end)
    .map(([name, state, end, origin]) => {
      const until = quantity(end)
      const days = until === null ? null : Math.floor((until - now) / DAY)
      return { name, state: state === 'valid' && days < 0 ? 'expired' : state, until, days, isTaken: origin === 'taken' }
    })
}

// What each setting weighs in the score of a host.
const POINTS = { passwords: 3, firewall: 3, keys: 3, clear: 2, age: 2, restart: 1 }
const POINT_STATES = ['bad', 'unknown', 'good']

// What was seen, when it says more than the point itself.
function seenOf(name, detail) {
  if (!detail || detail === '-' || name === 'passwords' || name === 'firewall') return null
  if (name !== 'keys') return detail
  const [many, ...path] = detail.split(':')
  const others = Number(many) - 1
  return `${path.join(':')}${others > 0 ? ` (+${others})` : ''}`
}

// What was not read, or too long ago, is unknown: it never counts as good.
export function hardening(output, now) {
  const at = quantity(pairs(output).at)
  if (at === null) return null
  const isOld = now - at > DAY
  const lines = output.split('\n').map((line) => line.split(' '))
  const points = Object.keys(POINTS).map((name) => {
    const [, state, detail] = lines.find((line) => line[0] === name) ?? []
    const isRead = !isOld && POINT_STATES.includes(state)
    return { name, state: isRead ? state : 'unknown', detail: isRead ? seenOf(name, detail) : null, weight: POINTS[name] }
  })
  const sum = (list) => list.reduce((total, one) => total + one.weight, 0)
  const score = Math.floor((PERCENT * sum(points.filter((one) => one.state === 'good'))) / sum(points))
  const left = points.filter((one) => one.state !== 'good').sort((a, b) => POINT_STATES.indexOf(a.state) - POINT_STATES.indexOf(b.state) || b.weight - a.weight)
  return { at, score, left }
}

const SYSTEM_TASKS = ['prepare', 'apply', 'back', 'restart']
const SYSTEM_ENDS = ['ready', 'current', 'applied', 'returned', 'restarted']
const SYSTEM_FAILURES = ['space', 'unread', 'fetch', 'build', 'backup', 'stale', 'restored', 'busy', 'interrupted']
const orNull = (text) => (text && text !== '-' ? text : null)

// The packages a host runs, the newer ones prepared, and what it ran before.
const RUN_ENDS = { ok: 'succeeded', failed: 'failed', timeout: 'scriptLate', stopped: 'cancelled' }

// What may be started on a host, with the values each asks for, and the last runs.
export function scripts(output) {
  const values = pairs((output ?? '').split('\n').filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  if (quantity(values.at) === null) return null
  const lines = output.split('\n').map((line) => line.split(' '))
  const about = (kind, name) => lines.filter((words) => words[0] === kind && words[1] === name)
  const items = lines.filter((words) => words[0] === 'script' && words.length === 8).map(([, name, schedule, suspended, since, next, minutes, after]) => ({
    name,
    text: about('text', name)[0]?.slice(2).join(' ') ?? null,
    schedule: orNull(schedule)?.replaceAll('_', ' ') ?? null,
    isSuspended: suspended === 'suspended',
    since: quantity(since),
    next: quantity(next),
    minutes: quantity(minutes),
    after: orNull(after),
    values: about('param', name).filter((words) => words.length === 6).map(([, , key, type, given, limits]) => {
      const [min, max] = type === 'number' ? limits.split('..').map(quantity) : [null, null]
      return { key, type, given: orNull(given), choices: type === 'choice' ? limits.split(',') : null, min, max }
    }),
  }))
  const runs = lines.filter((words) => words[0] === 'run' && words.length === 7 && Object.hasOwn(RUN_ENDS, words[4])).map(([, name, at, seconds, end, why, given]) => ({
    name,
    at: quantity(at),
    seconds: quantity(seconds),
    end: RUN_ENDS[end],
    why: why.startsWith('after:') ? 'after' : why === 'schedule' ? 'calendar' : 'asked',
    from: why.startsWith('after:') ? why.slice('after:'.length) : null,
    values: given === '-' ? [] : given.split(';'),
  })).reverse()
  return { at: quantity(values.at), total: quantity(values.count) ?? items.length, items, runs }
}

const EVENT_KINDS = ['publication.succeeded', 'publication.failed', 'script.succeeded', 'script.failed', 'alert.opened', 'alert.over', 'nidril.hello']
const RECEIVER_STATES = ['new', 'good', 'silent', 'unusable']
const DELIVERY_STATES = ['waiting', 'sent', 'failed']

// Who is told what happens on a host, and the last things sent to them.
export function events(output) {
  const lines = (output ?? '').split('\n').map((line) => line.split(' '))
  if (!lines.some(([first]) => /^at=\d+$/.test(first))) return null
  return {
    receivers: lines.filter((words) => words[0] === 'receiver' && words.length === 7 && RECEIVER_STATES.includes(words[2])).map(([, name, state, waiting, last, signed, kinds]) => ({ name, state, waiting: quantity(waiting) ?? 0, last: quantity(last), isSigned: signed === 'signed', kinds: kinds === '-' ? [] : kinds.split(',') })),
    sent: lines.filter((words) => words[0] === 'sent' && words.length === 9 && EVENT_KINDS.includes(words[3]) && DELIVERY_STATES.includes(words[5])).map(([, id, receiver, kind, subject, state, attempts, at, code]) => ({ id, receiver, kind: kind.replace('.', '_'), subject, state, attempts: quantity(attempts) ?? 0, at: quantity(at), code: quantity(code) })),
  }
}

const SCRIPT_VALUE = /^[A-Za-z0-9._:/@+,=-]{1,128}$/

// What is sent to start one, or nothing when a value cannot be what it expects.
export function scriptAction({ name, values }, given) {
  const isGood = ({ key, type, choices, min, max }) => {
    const value = given[key] ?? ''
    if (!SCRIPT_VALUE.test(value)) return false
    if (type === 'choice') return choices.includes(value)
    if (type !== 'number') return true
    return /^-?\d{1,15}$/.test(value) && (min === null || Number(value) >= min) && (max === null || Number(value) <= max)
  }
  return values.every(isGood) ? ['script run', name, ...values.map(({ key }) => `${key}=${given[key]}`)].join(' ') : null
}

export function system(output) {
  const values = pairs((output ?? '').split('\n').filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  if (quantity(values.at) === null) return null
  const words = output.split('\n').map((line) => line.split(' '))
  const [end, endedAt] = (values.ended ?? '').split(' ')
  const [id, kernel, dated] = (values.ready ?? '').split(' ')
  return {
    at: quantity(values.at),
    version: orNull(values.version),
    dated: quantity(values.dated),
    newer: quantity(values.newer),
    isLatest: values.newer === 'none',
    doing: SYSTEM_TASKS.includes(values.doing) ? values.doing : null,
    ended: SYSTEM_ENDS.includes(end) || SYSTEM_FAILURES.includes(end) ? { word: end, at: quantity(endedAt), isFailed: SYSTEM_FAILURES.includes(end) } : null,
    canRestart: values.restarts === 'on',
    mustRestart: values.restart === 'yes',
    back: quantity(values.back),
    count: quantity(values.count) ?? 0,
    ready: id ? { id, mustRestart: kernel === 'restart', dated: quantity(dated) } : null,
    changes: words.filter((line) => line[0] === 'change' && line.length === 4).map(([, name, from, to]) => ({ name, from: orNull(from), to: orNull(to) })),
    generations: words.filter((line) => line[0] === 'generation' && line.length === 5).map(([, number, at, version, place]) => ({ number: quantity(number), at: quantity(at), version: orNull(version), isCurrent: place === 'current', isBooted: place === 'booted' })),
  }
}

const DRIFTS = ['running', 'declared']

// The systems a host keeps, and what was changed on it without Nidril.
export function generations(output) {
  const values = pairs((output ?? '').split('\n').filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  if (quantity(values.at) === null) return null
  const words = output.split('\n').map((line) => line.split(' '))
  return {
    at: quantity(values.at),
    drifts: words.filter(([kind, what]) => kind === 'drift' && DRIFTS.includes(what)).map(([, what, since]) => ({ what, since: quantity(since) })),
    items: words.filter((line) => line[0] === 'generation' && line.length === 6).map(([, number, at, version, roles, name]) => {
      const all = roles.split(',')
      return { number: quantity(number), at: quantity(at), version: orNull(version), name: orNull(name), isRunning: all.includes('runs'), isNext: all.includes('boots'), isStarted: all.includes('started'), isApart: all.includes('apart') }
    }),
  }
}

const WEAK_RSA = 3072
const PASSWORDS = ['none', 'locked', 'set']
const KEY_WORDS = 9

// Who opens a session on a host: accounts, each with its keys.
export function accounts(output) {
  const at = quantity(pairs(output).at)
  if (at === null) return null
  const words = output.split('\n').map((line) => line.split(' '))
  const keysOf = (account) => words.filter(([kind, name]) => kind === 'key' && name === account).map((line) => {
    const [, , type, bits, print, limits, origin, last, comment] = line
    const isRead = line.length === KEY_WORDS
    return { type, bits: quantity(bits), print: isRead ? print : null, isLimited: limits === 'limited', isByHand: origin === 'hand', last: quantity(last), comment: comment && comment !== '-' ? comment : null, isWeak: type === 'DSA' || (type === 'RSA' && quantity(bits) < WEAK_RSA) }
  })
  return { at, accounts: words.filter(([kind]) => kind === 'account').map(([, name, , password, rights, ssh]) => ({ name, password: PASSWORDS.includes(password) ? password : 'unknown', rights: rights && rights !== '-' ? rights : null, hasSsh: ssh === 'yes', keys: keysOf(name) })) }
}

const HEALTHS = ['bad', 'worn', 'unknown', 'good']
const SIGNS = ['failing', 'critical', 'pending', 'unreadable', 'replaced', 'errors', 'used', 'missing', 'repairing', 'asleep', 'degraded', 'faulted', 'unavail', 'suspended', 'removed']

const PARTS = ['store', 'images', 'journals', 'releases', 'data', 'databases', 'tools', 'chosen', 'others']

// What takes the disk, the largest first, and what each clean-up would give back.
export function space(output) {
  const values = pairs(output)
  const at = quantity(values.at)
  if (at === null) return null
  const lines = output.split('\n').map((line) => line.split(' '))
  const of = (kind, length) => lines.filter((words) => words[0] === kind && words.length === length)
  return {
    at,
    missed: names(values.missed).filter((kind) => PARTS.includes(kind)),
    places: of('disk', 5).map(([, name, size, used, left]) => ({ name, size: quantity(size), used: quantity(used), left: quantity(left) })),
    parts: of('part', 4).filter(([, kind]) => PARTS.includes(kind)).map(([, kind, name, size]) => ({ kind, name: orNull(name), size: quantity(size) })),
    freed: of('free', 4).map(([, script, days, size]) => ({ script, days: quantity(days), size: quantity(size), isOffered: names(values.offered).includes(script) })),
  }
}

// The worst first. What was read long ago no longer says that a disk is well.
export function disks(output, now) {
  const at = quantity(pairs(output).at)
  if (at === null) return null
  const isOld = now - at > DAY
  const found = output.split('\n').map((line) => line.split(' ')).filter(([kind]) => ['disk', 'array', 'volume'].includes(kind)).map(([kind, name, state, why, heat, hours, used, model]) => {
    const known = HEALTHS.includes(state) ? state : 'unknown'
    const signs = (why ?? '').split(',').map((sign) => sign.split(':')).filter(([sign]) => SIGNS.includes(sign)).map(([sign, count]) => ({ sign, count: quantity(count) }))
    return { kind, name, state: isOld && known === 'good' ? 'unknown' : known, signs, heat: quantity(heat), hours: quantity(hours), used: quantity(used), model: model && model !== '-' ? model.replaceAll('_', ' ') : null }
  })
  return { at, found: found.sort((a, b) => HEALTHS.indexOf(a.state) - HEALTHS.indexOf(b.state)) }
}

const SUPPORTS = ['ended', 'ending', 'unknown', 'supported']
const PRODUCTS = {
  nixos: 'NixOS', debian: 'Debian', ubuntu: 'Ubuntu', alpine: 'Alpine Linux', fedora: 'Fedora', rocky: 'Rocky Linux', almalinux: 'AlmaLinux', rhel: 'Red Hat Enterprise Linux', centos: 'CentOS', ol: 'Oracle Linux', amzn: 'Amazon Linux', 'opensuse-leap': 'openSUSE Leap',
  node: 'Node.js', python: 'Python', php: 'PHP', ruby: 'Ruby', postgresql: 'PostgreSQL', mariadb: 'MariaDB', mysql: 'MySQL', redis: 'Redis', valkey: 'Valkey',
  nextjs: 'Next.js', nuxt: 'Nuxt', angular: 'Angular', laravel: 'Laravel', symfony: 'Symfony', django: 'Django', rails: 'Ruby on Rails',
}

// Until when each thing receives security fixes, the most urgent first. What was
// read long ago no longer says that a version still does.
export function support(output, now) {
  const values = pairs(output)
  const at = quantity(values.at)
  if (at === null) return null
  const isOld = now - at > DAY
  const items = output.split('\n').map((line) => line.split(' ')).filter((words) => words[0] === 'item' && words.length === 6).map(([, state, name, version, until, holder]) => {
    const known = SUPPORTS.includes(state) ? state : 'unknown'
    const day = Date.parse(`${until}T00:00:00Z`) / 1000
    return { state: isOld && known === 'supported' ? 'unknown' : known, name: name === 'system' ? null : (PRODUCTS[name] ?? name), version: orNull(version), until: Number.isNaN(day) ? null : day, holder }
  })
  const table = quantity(values.table)
  return { at, table, isTableOld: values.old === 'yes', unread: names(values.unread), left: Math.max(0, (quantity(values.total) ?? 0) - items.length), items: items.sort((a, b) => SUPPORTS.indexOf(a.state) - SUPPORTS.indexOf(b.state)) }
}

// Each line says whose it is: ">" was sent, "<" is the answer, "+" goes on.
export function explanation(output) {
  const lines = (output ?? '').split('\n').filter(Boolean)
  const facts = pairs(lines.filter((line) => /^[a-z]+=/.test(line)).join('\n'))
  const answer = []
  for (const line of lines) {
    if (line.startsWith('<')) answer.push(line.slice(1))
    if (line.startsWith('+') && answer.length) answer[answer.length - 1] += line.slice(1)
  }
  return {
    model: facts.model ?? null,
    at: quantity(facts.at),
    isLocal: facts.place === 'local',
    sent: lines.filter((line) => line.startsWith('>')).map((line) => line.slice(1)),
    answer: answer.filter(Boolean),
  }
}

const CHOICES = { choice_7: 7, choice_30: 30, choice_90: 90, choice_year: null }
const REASONS = ['planned', 'nofix', 'protected', 'unused', 'mistaken']
const KINDS = ['postponed', 'accepted']
const BACK = ['ended', 'exploited', 'exposed', 'fixable']

export const choices = Object.keys(CHOICES)
// What is planned, or waits for a fix, still applies.
export const reasonsNotApplicable = ['protected', 'unused', 'mistaken']
export const reasonsFor = (isFixed) => REASONS.filter((reason) => reason !== 'nofix' || !isFixed)

export function decisionAction({ application, flaw, choice, reason }) {
  const days = CHOICES[choice]
  return days === null ? `accept ${application} ${flaw} ${reason}` : `postpone ${application} ${flaw} ${days} ${reason}`
}

export function decisions(output, now) {
  return (output ?? '')
    .split('\n')
    .map((line) => line.split(' '))
    .filter((words) => words.length === 6 && KINDS.includes(words[2]) && REASONS.includes(words[3]) && quantity(words[4]) !== null)
    .map(([name, id, kind, reason, end, said]) => {
      const until = quantity(end)
      const state = said === 'held' && until <= now ? 'ended' : said
      return { name, id, kind, reason, until, isHeld: state === 'held', back: BACK.includes(state) ? state : null }
    })
}

const place = (list, value) => (list.includes(value) ? list.indexOf(value) : list.length)

// A decision read before the last report does not know what it says: it hides nothing.
export function weaknesses(agents, readings, now = Date.now() / 1000) {
  const reports = agents.flatMap(({ agent }) =>
    capabilities(readings.get(readingKey(agent, 'capabilities'))?.output).scanned.flatMap((name) => {
      const reading = readings.get(readingKey(agent, `vulnerabilities ${name}`))
      return reading ? [{ agent, name, readBy: reading.id, ...report(reading.output) }] : []
    }),
  )
  const decided = agents.flatMap(({ agent }) => {
    const reading = readings.get(readingKey(agent, 'decisions'))
    const isCurrent = (one) => reports.some((seen) => seen.agent === agent && seen.name === one.name && reading.id > seen.readBy)
    return reading ? decisions(reading.output, now).filter(isCurrent).map((one) => ({ ...one, agent })) : []
  })
  const decisionOf = (agent, name, id) => decided.find((one) => one.agent === agent && one.name === name && one.id === id) ?? null
  const items = reports
    .flatMap(({ agent, name, exposure, items: found }) => found.map((item) => ({ ...item, agent, name, exposure, urgency: urgency(item, exposure), decision: decisionOf(agent, name, item.id) })))
    .filter((item) => !item.decision?.isHeld)
  const order = (a, b) =>
    place(URGENCIES, a.urgency) - place(URGENCIES, b.urgency) ||
    Number(b.isExploited) - Number(a.isExploited) ||
    place(SEVERITIES, a.severity) - place(SEVERITIES, b.severity) ||
    Number(b.score ?? 0) - Number(a.score ?? 0)
  return { reports, items: items.sort(order), aside: decided.filter((one) => one.isHeld) }
}

// Where the correction of a flaw stands, in the order of the board.
export const FLAW_STATES = ['new', 'todo', 'progress', 'partial', 'fixed', 'not_applicable']
export const NOT_APPLICABLE = 'not_applicable'
export const NOBODY = '-'
const SETTLED = ['fixed', NOT_APPLICABLE]
export const isOpenFlaw = ({ state }) => !SETTLED.includes(state)

// The most urgent first. Nobody in charge is asked for like anyone else.
export function followed(flaws, { application = '', person = '' } = {}) {
  return flaws
    .filter((one) => FLAW_STATES.includes(one.state))
    .map(({ flaw, application: name, exploited, fixed_version: fixed, changed_at: changedAt, changed_by: changedBy, ...one }) => {
      const item = { ...one, id: flaw, name, isExploited: exploited, fixed, changedAt, changedBy }
      return { ...item, urgency: urgency(item, one.exposure) }
    })
    .filter((one) => (!application || one.name === application) && (!person || (one.person ?? NOBODY) === person))
    .sort((a, b) => place(URGENCIES, a.urgency) - place(URGENCIES, b.urgency) || Number(b.score ?? 0) - Number(a.score ?? 0) || a.id.localeCompare(b.id))
}

// The next column on that side, or none. What does not apply is taken up again as new.
export function besideFlaw(state, side) {
  if (state === NOT_APPLICABLE) return side < 0 ? FLAW_STATES[0] : null
  return FLAW_STATES[FLAW_STATES.indexOf(state) + side] ?? null
}

// Who may change an application, as far as the rules one may read tell it.
export function keepers(rules, row, agent) {
  const named = (effect) => rules.filter((rule) => rule.effect === effect && rule.verb === 'deploy' && reaches(rule, row, agent)).map(({ principal }) => principal)
  const denied = named('deny')
  return [...new Set(named('allow'))].filter((one) => !denied.includes(one)).sort()
}

const DOMAIN = /^(?=.{3,253}$)([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?\.)+(?!\d+$)[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?$/

export const isDomain = (text) => DOMAIN.test(text)

// How a measure is reckoned, over how long, and beyond what it is a problem.
export const RECKONINGS = ['rate', 'share', 'average', 'maximum']
export const WINDOWS = ['5m', '15m', '60m', '360m', '1440m']
const MEASURE = /^[a-zA-Z_:][a-zA-Z0-9_:]{0,99}(\{[a-zA-Z_][a-zA-Z0-9_]{0,99}=[A-Za-z0-9_./-]{1,64}\*?\})?$/
const BOUND = /^(0|[1-9]\d{0,11})(\.\d{1,3})?$/

export function ruleText({ how, measure, whole, window, side, bound }) {
  const isShare = how === 'share'
  const isRight = RECKONINGS.includes(how) && MEASURE.test(measure) && (!isShare || MEASURE.test(whole)) && /^[1-9]\d{0,3}m$/.test(window) && ['above', 'below'].includes(side) && BOUND.test(bound)
  return isRight ? [how, measure, ...(isShare ? ['of', whole] : []), window, side, bound].join(' ') : null
}

export function ruleOf(text) {
  const [how, measure, ...rest] = (text ?? '').split(' ')
  const whole = rest[0] === 'of' ? rest[1] : ''
  const [window, side, bound] = rest[0] === 'of' ? rest.slice(2) : rest
  const rule = { how, measure, whole, window, side, bound }
  return bound && ruleText(rule) === text ? rule : null
}

// How often a rule would have been told over the measures kept.
export function foreseen(output) {
  const values = pairs(output)
  const points = quantity(values.points)
  if (points === null) return null
  return { from: quantity(values.from), points, fired: quantity(values.fired), minutes: quantity(values.minutes), last: quantity(values.last), least: decimal(values.least), most: decimal(values.most), now: decimal(values.now) }
}

export const MOST_FIGURES = 4

// Where an application tells a figure, and the variable with the key it takes.
const FIELD = /^[A-Za-z0-9_-]+(\.[A-Za-z0-9_-]+)*$/
const KEY_HEADER = /^[A-Za-z][A-Za-z0-9-]{0,63}$/
const OWN_KEY_HEADERS = ['host', 'content-length', 'transfer-encoding', 'connection']

export function figureText({ path, field, header, variable }) {
  const isKeyed = Boolean(header || variable)
  const isRight = isOwnPath(path) && field.length <= 200 && FIELD.test(field) && (!isKeyed || (KEY_HEADER.test(header) && !OWN_KEY_HEADERS.includes(header.toLowerCase()) && /^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(variable)))
  return isRight ? [path, field, ...(isKeyed ? [header, variable] : [])].join(' ') : null
}

// Boards: what each panel shows, as the controller checks it again.
export const BOARD_HOURS = [1, 6, 24, 168]
export const HOST_SHARES = ['cpu', 'memory', 'disk']
export const MOST_PANELS = 24
const BOARD_NAME = /^[a-z0-9-]{1,40}$/
export const isBoardName = (name) => BOARD_NAME.test(name)

// How a panel measures, without the bound a rule has.
export function reckoningText({ how, measure, whole, window }) {
  const rule = ruleText({ how, measure, whole, window, side: 'above', bound: '0' })
  return rule && rule.slice(0, -' above 0'.length)
}

// A file somebody gives: read whole or not at all. The controller judges the rest.
export function boardOfFile(text) {
  let board = null
  try {
    board = JSON.parse(text)
  } catch {
    return null
  }
  const isBoard = board?.version === 1 && typeof board.name === 'string' && isBoardName(board.name) && Array.isArray(board.panels) && board.panels.length <= MOST_PANELS
  return isBoard ? { version: 1, name: board.name, panels: board.panels } : null
}

// Where a panel is read: the host it was made for, else the one that can show it.
export function placeOf(panel, rows, agents) {
  const all = panel.kind === 'host' ? agents.map(({ agent }) => ({ agent, name: 'host', unit: null })) : rows.filter((row) => row.name === panel.application && (panel.kind === 'measure' || row.readable))
  return all.find(({ agent }) => agent === panel.host) ?? (all.length === 1 || panel.kind !== 'host' ? all[0] : null) ?? null
}

export function questionOf(panel, place) {
  if (panel.kind === 'journal') return panel.words ? `find ${place.unit} ${panel.words}` : `logs ${place.unit}`
  return `draw ${place.name} ${panel.measure} ${panel.hours}h`
}

export function drawing(output) {
  const values = pairs(output)
  const from = quantity(values.from)
  const step = quantity(values.step)
  if (from === null || step === null || !values.values) return null
  const points = values.values.split(',').map((value) => (value !== '-' && Number.isFinite(Number(value)) ? Number(value) : null))
  const known = points.filter((value) => value !== null)
  if (!known.length) return { from, step, points, least: null, most: null, last: null }
  return { from, step, points, least: Math.min(...known), most: Math.max(...known), last: points.at(-1) }
}

// The private network of a host: who may come in, and when each last did.
const DEVICE_LINE = /^device (\S+) (\S+) (\d+|-) (\d+|-) (\d+|-)$/
export const isTunnelKey = (text) => /^[A-Za-z0-9+/]{42}[AEIMQUYcgkosw048]=$/.test(text)

export function network(output) {
  const values = pairs(output)
  if (!values.tool || !values.network) return null
  const devices = (output ?? '').split('\n').map((line) => DEVICE_LINE.exec(line)).filter(Boolean).map(([, name, address, seen, received, sent]) => ({ name, address, seen: quantity(seen), received: quantity(received), sent: quantity(sent) }))
  return { tool: values.tool, key: values.key ?? null, endpoint: values.endpoint ?? null, range: values.network, devices }
}

// What a device is given to come in. Without its own key, it is for the one who has it to add.
export function tunnelText({ secret, address, key, endpoint, range }) {
  return ['[Interface]', `PrivateKey = ${secret ?? ''}`, `Address = ${address}/32`, '', '[Peer]', `PublicKey = ${key}`, `Endpoint = ${endpoint}`, `AllowedIPs = ${range}`, 'PersistentKeepalive = 25', ''].join('\n')
}

const FOUND_REASONS = ['ready', 'taken', 'stack', 'rights', 'settings', 'image', 'folders', 'ports']
const TAKEN_ENDS = ['absent', 'different', 'already', 'room', 'stop', 'answer']
const MOST_NAME = 19

// What runs on a host without Nidril, and what was taken over.
export function found(output) {
  const values = pairs(output)
  const at = quantity(values.at)
  if (at === null) return null
  const lines = output.split('\n').map((line) => line.split(' '))
  const of = (kind, length) => lines.filter((words) => words[0] === kind && words.length === length)
  return {
    at,
    missed: names(values.missed),
    containers: of('container', 9).map(([, name, engine, state, project, image, port, folder, why]) => ({ name, engine, isUp: state === 'up', project: orNull(project), image: orNull(image), port: quantity(port), folder: orNull(folder), why: FOUND_REASONS.includes(why) ? why : 'settings' })),
    units: of('unit', 3).map(([, name, ports]) => ({ name, ports: names(ports) })),
    taken: of('took', 7).map(([, name, engine, container, when, end, why]) => ({ name, engine, container, at: quantity(when), isDone: end === 'ok', why: TAKEN_ENDS.includes(why) ? why : null })).reverse(),
  }
}

// A name of ours made from the one a person gave to a container.
export const nameFrom = (text) => text.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^[^a-z]+/, '').slice(0, MOST_NAME).replace(/-+$/, '')

// Another name than the one it has: two containers of one name cannot live together.
export function freeName(taken) {
  const name = nameFrom(taken)
  return name === taken ? `${name.slice(0, MOST_NAME - 2).replace(/-+$/, '')}-2` : name
}

// The domains the customers of an application bring, and how far each got.
const DOMAIN_LINE = /^domain (\S+) (served|preparing|refused|failed) (\d+)$/

export function domains(output) {
  const values = pairs(output)
  const items = (output ?? '').split('\n').map((line) => DOMAIN_LINE.exec(line)).filter(Boolean).map(([, name, state, at]) => ({ name, state, at: Number(at) }))
  return { application: values.application ?? null, most: quantity(values.most), served: quantity(values.served), items }
}

// The line of a host to the gateway it is visited through.
export function uplink(output) {
  const values = pairs(output)
  return { key: values.key ?? null, gateway: values.gateway ?? null, address: values.address ?? null, seen: quantity(values.seen) || null }
}

// The lines of a host to the others it is linked to.
export function mesh(output) {
  const values = pairs(output)
  const seen = (output ?? '').split('\n').map((line) => /^peer (\S+) (\S+) (\d+)$/.exec(line)).filter(Boolean)
  return { key: values.key ?? null, endpoint: values.endpoint ?? null, peers: new Map(seen.map(([, name, , at]) => [name, quantity(at) || null])) }
}

// The first number no host has, known of those that answered.
const MESH_RANGE = '10.91.0.'
const MESH_LAST = 254
export function freeMeshAddress(taken) {
  for (let number = 1; number <= MESH_LAST; number += 1) if (!taken.includes(`${MESH_RANGE}${number}`)) return `${MESH_RANGE}${number}`
  return null
}

// A line that holds is heard of every two minutes at the most.
const LINE_SILENCE = 300
export const isLineUp = (seen, now) => seen !== null && now - seen < LINE_SILENCE

// A NAS is as well as the worst of what it says. What is old says nothing.
const NAS_SILENCE = 1800
const NAS_ANSWERS = ['here', 'silent', 'refused']
export function nas(output, now) {
  const words = (output ?? '').split('\n').map((line) => line.split(' '))
  const [, product, answer, at] = words.find(([kind]) => kind === 'nas') ?? []
  if (!NAS_ANSWERS.includes(answer)) return null
  const counts = Object.fromEntries(['pools', 'disks', 'apps', 'alerts'].map((kind) => [kind, quantity(words.find(([one]) => one === kind)?.[1])]))
  const parts = words.filter(([kind, , state]) => ['pool', 'disk', 'app'].includes(kind) && HEALTHS.includes(state)).map(([kind, name, state, why]) => ({ kind, name, state, why: (why ?? '-').replace(/[_:]/g, ' ') }))
  const alerts = words.filter(([kind, state]) => kind === 'alert' && HEALTHS.includes(state)).map(([, state, ...text]) => ({ state, text: text.join(' ') }))
  const unread = words.filter(([kind]) => kind === 'unread').map(([, part]) => part)
  const isOld = now - Number(at) > NAS_SILENCE
  const worst = HEALTHS.find((state) => [...parts, ...alerts].some((one) => one.state === state)) ?? 'unknown'
  return { product, answer, at: quantity(at), counts, parts, alerts, unread, canWrite: words.some(([kind, word]) => kind === 'key' && word === 'writes'), state: answer !== 'here' ? 'bad' : isOld ? 'unknown' : worst }
}

// What would make another application like one that is there: orders, shown before
// they are sent, and what none of them takes along.
const LEFT_BEHIND = ['address', 'hooks', 'groups', 'lent', 'keys', 'rest', 'data']
export function cloning(output) {
  const lines = (output ?? '').split('\n')
  const of = (key) => lines.filter((line) => line.startsWith(key)).map((line) => line.slice(key.length))
  const actions = of('action=').filter((action) => action.startsWith('together '))
  if (!actions.length) return null
  return { actions, steps: actions.flatMap((action) => action.split(' + ').slice(1)), without: of('without=').filter((one) => LEFT_BEHIND.includes(one)) }
}

const SUPPOSED = ['lock', 'package', 'procfile', 'compose', 'port', 'more']
const RECOGNISED = /^(site|node|dockerfile|compose|procfile) ([A-Za-z0-9._:-]+)$/
// What the host says a repository is: one kind and its plan, or several to choose from.
export function recognised(output) {
  const lines = (output ?? '').split('\n')
  const of = (key) => lines.filter((line) => line.startsWith(key)).map((line) => line.slice(key.length))
  const kindOf = (text) => {
    const [, kind, detail] = RECOGNISED.exec(text ?? '') ?? []
    return kind ? { kind, detail: detail === '-' ? '' : detail } : null
  }
  const choices = (output ?? '').split(/^choice=/m).slice(1).map((part) => {
    const [first, ...rest] = part.split('\n')
    const plan = proposal(rest.join('\n').replace(/^plan=/m, 'action='))
    return plan && kindOf(first) && { ...kindOf(first), plan }
  }).filter(Boolean)
  return { kind: kindOf(of('kind=')[0]), choices, unhandled: of('unhandled='), notes: of('note=').filter((one) => SUPPOSED.includes(one)) }
}

// What a repository asks for itself: shown, then asked as it is.
export function proposal(output) {
  const lines = (output ?? '').split('\n')
  const action = lines.find((line) => line.startsWith('action=together '))?.slice('action='.length) ?? null
  if (!action) return null
  const needs = lines.map((line) => /^needs=([A-Z][A-Z0-9_]*) ?(.*)$/.exec(line)).filter(Boolean).map(([, name, text]) => ({ name, text }))
  const left = lines.map((line) => /^left=(\d+) (line|type|script|pace|twice)$/.exec(line)).filter(Boolean).map(([, at, why]) => ({ at: Number(at), why }))
  return { action, steps: action.split(' + ').slice(1), needs, left, about: lines.find((line) => line.startsWith('about='))?.slice('about='.length) ?? '' }
}
