import * as facts from './facts.mjs'
import { TEMPLATES } from './templates.mjs'
import { ADDRESSLESS, ENGINES, board, memoryUsed, scopeText, serviceTiles } from './views.mjs'

const GIB = 1024 ** 3
const MIB = 1024 ** 2
const KIB = 1024
const PERCENT = 100
const LED_ROWS = 20
const GRAPH_WIDTH = 300
const GRAPH_HEIGHT = 100
const ERROR_SHARE = 5
const SHOWN_IN_CARD = 4
const SHOWN_BUILDS = 20
const BUILD_BADGES = { queued: 'queued', running: 'running', succeeded: 'succeeded', skipped: 'unknown', failed: 'failed', cancelled: 'cancelled', unknown: 'unknown' }
const SHOWN_RECENT = 5
const SHORT_REVISION = 7
const MILLISECONDS = 1000
// Close enough to the last line to stay with it.
const AT_END = 8
const SPEED_LINE = '<script defer src="/_nidril/speed.js"></script>'
const VISITS_LINE = '<script defer src="/_nidril/visits.js"></script>'
const MINUTE = 60
const WHOLE = 100
const NEEDS_ATTENTION = ['failed', 'offline']

export const SERVICE_TABS = ['summary', 'deployments', 'logs', 'configuration', 'tasks', 'network', 'data', 'permissions']
export const COPY_DELAYS = { copy_60: '60', copy_600: '600', copy_3600: '3600', copy_86400: '86400' }
export const MCP_TOOLS = ['agents', 'jobs', 'audit', 'flaws', 'projects', 'inspect', 'ports', 'capabilities', 'logs', 'vulnerabilities', 'decisions', 'stages', 'pages', 'copies']
const MODELS = [
  { kind: 'site', letter: 'S', help: 'siteHelp' },
  { kind: 'node', letter: 'N', help: 'nodeHelp' },
  { kind: 'dockerfile', letter: 'D', help: 'dockerfileHelp' },
  { kind: 'compose', letter: 'M', help: 'composeHelp' },
  { kind: 'image', letter: 'C', help: 'imageHelp' },
  { kind: 'database', letter: 'P', help: 'databaseHelp' },
]

// A role of the host and the tools that can hold it, one instead of another.
export const ROLES = [
  { role: 'probes', tools: [{ name: 'gatus', note: 'toolAutomatic' }, { name: 'uptime-kuma', note: 'toolManual' }] },
  { role: 'signin', tools: [{ name: 'pocket-id', note: 'toolSignin' }, { name: 'authelia', note: 'toolAuthelia' }] },
  { role: 'network', tools: [{ name: 'wireguard', note: 'toolWireguard' }] },
  { role: 'guard', tools: [{ name: 'fail2ban', note: 'toolGuard' }, { name: 'crowdsec', note: 'toolGuard' }] },
  { role: 'registry', tools: [{ name: 'distribution', note: 'toolRegistry' }] },
  { role: 'vault', tools: [{ name: 'openbao', note: 'toolVault' }] },
  { role: 'files', tools: [{ name: 'garage', note: 'toolGarage' }, { name: 'versitygw', note: 'toolVersity' }] },
  { role: 'logs', tools: [{ name: 'victorialogs', note: 'toolLogs' }, { name: 'loki', note: 'toolLogs' }] },
  { role: 'metrics', tools: [{ name: 'prometheus', note: 'toolMeasures' }, { name: 'victoriametrics', note: 'toolMeasures' }] },
]
const JOIN_BADGES = { signin: 'succeeded', own: '', none: 'unknown' }
const VERSION_BADGES = { current: 'succeeded', newer: 'unknown', unknown: 'unmeasured' }
const RULE_NAMES = { sshd: 'rule_ssh', 'nidril-web': 'rule_web' }
const MEASURE_NAMES = { cpu: 'load', memory: 'memory', disk: 'diskUsed' }
const UNIT_BADGES = { online: 'succeeded', failed: 'failed', unitStopped: 'failed', unitAbsent: 'failed', unmeasured: 'unknown' }
const SIGNAL_BADGES = { signalHeard: 'succeeded', signalWaiting: 'unknown', signalLate: 'failed', failed: 'failed' }
const PROBE_BADGES = { up: 'online', down: 'failed', unknown: 'unmeasured' }
const CERTIFICATE_BADGES = { valid: 'succeeded', expired: 'failed', untrusted: 'failed', absent: 'failed' }
const SCAN = 'nidril-scan'
const SAVE = 'restic-backups-nidril'
const TRIAL = 'nidril-backup-trial'
const SHOWN_WEAKNESSES = 200
const SHOWN_IN_COLUMN = 30
const URGENCY_BADGES = { now: 'failed', soon: 'awaiting_approval', plan: 'cancelled', watch: '' }

const STATES = {
  online: ['online', 'online'],
  offline: ['offline', 'offline'],
  failed: ['failed', 'levelBad'],
  stopped: ['cancelled', 'stopped'],
  asleep: ['cancelled', 'asleep'],
  unmeasured: ['', 'levelUnknown'],
}

export function screens({ t, element, button, when, soon, act }) {
  const box = (tag, className, ...children) => {
    const node = element(tag, null, className)
    node.append(...children.filter((child) => child !== null && child !== undefined))
    return node
  }
  const icon = (name) => {
    const mark = element('i', null, `icon ${name}`)
    mark.setAttribute('aria-hidden', 'true')
    return mark
  }
  const link = (text, href, className) => {
    const node = element('a', text, className)
    node.href = href
    return node
  }
  const outside = (text, href) => {
    const node = link(text, href)
    node.target = '_blank'
    node.rel = 'noreferrer noopener'
    return node
  }
  const badge = (state) => element('span', t(state), `badge ${state}`)
  const stateBadge = (state) => element('span', t(STATES[state][1]), `badge ${STATES[state][0]}`)
  const initial = (name) => {
    const node = element('span', name.slice(0, 1).toUpperCase(), 'initial')
    node.setAttribute('aria-hidden', 'true')
    return node
  }
  const count = (key, n) => t(key).replace('{n}', String(n))
  const shown = (value) => value ?? '—'
  const percent = (value) => (value === null ? '—' : `${value} %`)
  const number = (value) => value.toLocaleString(act.language())
  const size = (bytes) => {
    if (bytes === null) return '—'
    return bytes >= GIB ? `${(bytes / GIB).toFixed(1)} GiB` : `${Math.round(bytes / MIB)} MiB`
  }
  const serviceHref = (row, tab = 'summary') => `#service/${encodeURIComponent(row.agent)}/${encodeURIComponent(row.name)}/${tab}`

  const stat = (name, label, value, caption, total) => {
    const figure = element('p', null, 'number')
    figure.append(value)
    if (total !== undefined) figure.append(element('small', ` / ${total}`))
    const head = box('p', 'stat-label', element('span', label), icon(name))
    return box('div', 'stat', head, figure, element('p', caption, 'muted'))
  }
  const stats = (...items) => box('div', 'stat-row', ...items)

  const panel = (title, body, extra, note) => {
    const text = box('div', null, element('h2', title), note ? element('p', note, 'muted') : null)
    return box('section', 'panel block', box('div', 'panel-head', text, extra), body)
  }
  const pairs = (list) =>
    box('dl', 'pairs', ...list.map(([label, value]) => {
      const dd = element('dd')
      dd.append(value)
      return box('div', null, element('dt', label), dd)
    }))
  const nothing = (key = 'empty') => element('p', t(key), 'empty')

  const table = (title, columns, rows, empty) => {
    const head = box('tr', null, ...columns.map((column) => {
      const th = element('th', column ? t(column) : '')
      th.scope = 'col'
      return th
    }))
    const body = rows.map((cells) =>
      box('tr', null, ...cells.map((value, index) => {
        const cell = element(index ? 'td' : 'th')
        if (!index) cell.scope = 'row'
        else if (columns[index]) cell.dataset.label = t(columns[index])
        cell.append(value)
        return cell
      })),
    )
    const grid = box('table', null, element('caption', title, 'visually-hidden'), box('thead', null, head), box('tbody', null, ...body))
    const scroll = box('div', 'scroll', grid)
    scroll.tabIndex = 0
    return rows.length ? scroll : nothing(empty)
  }

  const meter = (value) => {
    const bar = element('meter')
    bar.max = PERCENT
    bar.value = value ?? 0
    bar.setAttribute('aria-hidden', 'true')
    return bar
  }

  const measureButton = () => {
    const node = button(t(act.isMeasuring() ? 'measuring' : 'measure'), act.measure)
    node.disabled = act.isMeasuring()
    node.title = t('measureHelp')
    return node
  }

  const graph = (title, note, series, latest) => {
    return plotted(title, note, series, percent(latest), ['100%', '50%', '0%'])
  }
  // Counts have no end of their own: the highest hour is the top.
  const counted = (title, note, values, total) => {
    const most = Math.max(...values, 2)
    return plotted(title, note, values.map((value) => (value / most) * PERCENT), number(total), [number(most), '', '0'], 'day')
  }
  const plotted = (title, note, series, latest, marks, span) => {
    const head = box('div', 'series-head', box('div', null, element('h3', title), element('p', note, 'muted')), element('p', latest, 'number'))
    const known = series.filter((value) => value !== null)
    const plot = act.look('graph') === 'curve' ? curve(known) : leds(series)
    if (span) plot.classList.add(span)
    plot.setAttribute('role', 'img')
    plot.setAttribute('aria-label', `${title} ${latest}`)
    const axis = box('div', 'axis', ...marks.map((mark) => element('span', mark)))
    axis.setAttribute('aria-hidden', 'true')
    return box('div', 'series', head, box('div', 'plot', axis, plot))
  }
  const leds = (series) =>
    box('div', 'led-plot', ...series.map((value) => {
      const column = element('i')
      column.style.setProperty('--lit', String(value === null ? 0 : Math.round((value / PERCENT) * LED_ROWS)))
      return column
    }))
  const curve = (values) => {
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
    svg.setAttribute('viewBox', `0 0 ${GRAPH_WIDTH} ${GRAPH_HEIGHT}`)
    svg.setAttribute('preserveAspectRatio', 'none')
    svg.classList.add('curve-plot')
    const gap = values.length > 1 ? GRAPH_WIDTH / (values.length - 1) : GRAPH_WIDTH
    const drawn = values.length === 1 ? [values[0], values[0]] : values
    const line = document.createElementNS('http://www.w3.org/2000/svg', 'polyline')
    line.setAttribute('points', drawn.map((value, index) => `${index * gap},${GRAPH_HEIGHT - value}`).join(' '))
    svg.append(line)
    return svg
  }
  const graphChoice = () => {
    const group = box('div', 'segmented', ...['led', 'curve'].map((style) => {
      const node = button(t(style), () => act.prefer('graph', style))
      node.setAttribute('aria-pressed', String(act.look('graph') === style))
      return node
    }))
    group.setAttribute('role', 'group')
    group.setAttribute('aria-label', t('mode'))
    return group
  }
  const resources = (data) => {
    const last = data.samples.at(-1) ?? { load: null, memory: null }
    const graphs = box(
      'div',
      'series-pair',
      graph(t('load'), t('loadNote'), data.samples.map((one) => one.load), last.load),
      graph(t('memory'), t('memoryNote'), data.samples.map((one) => one.memory), last.memory),
    )
    return panel(t('resources'), data.agents.length ? graphs : nothing(), graphChoice(), t('sinceOpen'))
  }

  const limitOf = ({ environment, name, used, quota }) => {
    const words = used === null ? t('quotaMost') : t('quotaUsed').replace('{used}', String(used))
    const text = words.replace('{most}', String(quota))
    return element('span', environment ? `${name ?? environment} : ${text}` : text, used !== null && used >= quota ? 'full' : undefined)
  }
  const projectCard = (project) => {
    const lines = [
      ...project.services.map((row) => [link(row.title, serviceHref(row)), t(row.kind), row.state]),
      ...project.links.map((tile) => [outside(tile.name, tile.url), t('tool'), 'unmeasured']),
    ]
    const online = project.services.filter((row) => row.state === 'online').length
    const total = lines.length
    const list = box('ul', 'project-services', ...lines.slice(0, SHOWN_IN_CARD).map(([name, kind, state]) => {
      const dot = element('i', null, `state-dot ${state}`)
      dot.title = t(STATES[state][1])
      return box('li', null, dot, name, element('span', kind, 'muted'))
    }))
    const broken = project.services.some((row) => NEEDS_ATTENTION.includes(row.state))
    let foot = element('span', t('toSetUp'), 'badge')
    const watched = project.services.length
    if (total) foot = element('span', t('levelUnknown'), 'badge')
    if (watched) foot = element('span', `${online}/${watched} ${t('online').toLowerCase()}`, `badge ${online === watched ? 'online' : broken ? 'failed' : 'unknown'}`)
    const title = box('h3', null, link(project.title, `#services/${encodeURIComponent(project.name)}`))
    const called = (name) => project.places.find((one) => one.kind === 'environment' && one.environment === name)?.name ?? name
    const about = [project.title === project.name ? null : project.name, ...project.environments.map(called)].filter(Boolean)
    const names = box('div', null, title, element('p', about.join(' · ') || t('links'), 'muted'))
    const limits = project.places.filter((one) => one.quota !== null).map((one) => limitOf(one))
    const marks = [...project.tags.map((tag) => element('span', tag)), ...limits]
    const edit = project.places.length ? button(t('placeEdit'), () => act.namePlace(project.places), 'quiet') : null
    const body = total ? list : element('p', t('readyForService'), 'project-empty')
    return box('article', 'project-card', box('div', 'project-top', initial(project.name), names, icon('arrow')), marks.length ? box('p', 'tags', ...marks) : null, body, box('div', 'project-foot', element('span', count('serviceCount', total), 'muted'), edit, foot))
  }

  const serviceCard = (row) => {
    const title = box('h3', null, link(row.title, serviceHref(row)))
    const about = [row.title === row.name ? null : row.name, shown(row.project)].filter(Boolean).join(' · ')
    const head = box('div', 'project-top', initial(row.title), box('div', null, title, element('p', about, 'muted')), stateBadge(row.state))
    const tags = box('p', 'tags', element('span', t(row.kind)), row.environment ? element('span', row.environment) : null, ...row.tags.map((tag) => element('span', tag)))
    const use = box('dl', 'usage', box('div', null, element('dt', t('memory')), element('dd', size(row.memory))), box('div', null, element('dt', t('restarts')), element('dd', String(shown(row.restarts)))))
    const revision = row.release.current ? element('code', row.release.current.slice(0, SHORT_REVISION)) : element('span', '—')
    return box('article', 'project-card service-card', head, tags, use, box('div', 'project-foot', element('span', row.agent, 'muted'), revision))
  }

  const linkCard = (tile) =>
    box('article', 'project-card service-card', box('div', 'project-top', initial(tile.name), box('div', null, box('h3', null, outside(tile.name, tile.url)), element('p', shown(tile.project), 'muted')), stateBadge('unmeasured')), box('p', 'tags', element('span', t('tool'))), box('div', 'project-foot', element('span', tile.address, 'muted')))

  const recent = (changes, all = '#deployments') => {
    const rows = changes.slice(0, SHOWN_RECENT).map((change) => {
      const text = box('span', 'release-name', element('b', change.name), element('small', `${t(change.verb)} · ${change.agent}`, 'muted'))
      const row = button('', () => act.detail(change.id), 'release-row')
      row.append(text, badge(change.state), element('small', change.at ? when(change.at) : `#${change.id}`, 'muted'), icon('arrow'))
      return box('li', null, row)
    })
    return panel(t('recentDeployments'), rows.length ? box('ul', 'releases', ...rows) : nothing(), link(t('seeAll'), all, 'quiet'))
  }

  const QUICK = [
    ['store', 'install', 'catalogue'],
    ['data', 'manageData', 'data'],
    ['chart', 'observability', 'observability'],
    ['terminal', 'readLogs', 'logs'],
  ]
  const quick = () =>
    box('div', 'quick', ...QUICK.map(([picture, title, page]) => {
      const node = link(null, `#${page}`, 'quick-link')
      node.append(icon(picture), box('span', null, element('b', t(title)), element('small', t(page), 'muted')), icon('arrow'))
      return node
    }))

  const boardOf = (data) => board({ agents: data.agents, jobs: data.jobs, releases: data.releases, tiles: serviceTiles(data.tiles) })
  const everything = (data) => {
    const LEVELS = { bad: ['failed', 'levelBad'], warn: ['unknown', 'levelWarn'], ok: ['succeeded', 'levelOk'], unknown: ['', 'levelUnknown'] }
    const rows = boardOf(data).map((item) => {
      const name = box('span', null, item.url ? outside(item.name, item.url) : element('b', item.name), item.detail ? element('small', ` ${item.detail}`, 'muted') : null)
      const [style, word] = LEVELS[item.level]
      return [name, t(item.kind), element('span', t(word), `badge ${style}`), t(item.event), item.version || '—', item.since ? when(item.since) : '—']
    })
    return panel(t('board'), table(t('board'), ['name', 'kind', 'state', 'happening', 'version', 'since'], rows))
  }

  const section = (title, total, ...extra) => box('div', 'section-head', box('h2', null, title, total === null ? null : element('small', String(total), 'count')), box('div', 'actions', ...extra))

  const overview = (data) => {
    const online = data.rows.filter((row) => row.state === 'online').length
    const active = data.jobs.filter((job) => ['queued', 'running'].includes(job.state)).length
    const figures = stats(
      stat('cube', t('services'), String(online), t('online'), data.rows.length),
      stat('server', t('hosts'), String(data.agents.filter((agent) => agent.online).length), t('hostsNote'), data.agents.length),
      stat('task', t('activeJobs'), String(active), t('activeJobsNote')),
      stat('download', t('backups'), String(savedOf(data).filter(isProven).length), t('backupsNote'), data.agents.length),
    )
    const expert = act.look('mode') === 'expert'
    return [
      figures,
      ...(expert ? [everything(data)] : []),
      section(t('yourProjects'), data.projects.length, link(t('allProjects'), '#projects', 'quiet')),
      data.projects.length ? box('div', 'card-grid', ...data.projects.map(projectCard)) : nothing('noProject'),
      box('div', 'split', resources(data), recent(data.changes)),
      section(t('quick'), null),
      quick(),
    ]
  }


  const searchBar = (label, total, ...extra) => {
    const input = element('input')
    input.type = 'search'
    input.autocomplete = 'off'
    input.placeholder = t('search')
    input.value = act.query()
    input.setAttribute('aria-label', label)
    input.addEventListener('input', () => act.search(input))
    const found = element('p', count('count', total), 'muted')
    found.setAttribute('role', 'status')
    return box('div', 'panel tools', box('div', 'grow', input), ...extra, found)
  }
  const choice = (label, options, value, onChange) => {
    const select = element('select')
    select.setAttribute('aria-label', label)
    for (const [key, text] of options) {
      const option = element('option', text)
      option.value = key
      select.append(option)
    }
    select.value = value
    select.addEventListener('change', () => onChange(select.value))
    return select
  }

  const projectsPage = (data, [wanted = '']) => {
    if (!data.projects.length) return [nothing('noProject')]
    const fits = (one) => !wanted || one.tags.includes(wanted) || one.services.some((row) => row.tags.includes(wanted))
    const texts = (one) => [one.name, one.title, ...one.tags, ...one.places.flatMap(({ environment, name }) => [environment, name]), ...one.environments, ...one.services.flatMap((row) => [row.name, row.title, ...row.tags]), ...one.links.map((tile) => tile.name)]
    const cards = data.projects.filter((one) => fits(one) && act.matches(texts(one))).map(projectCard)
    const tags = [...new Set(data.projects.flatMap((one) => [...one.tags, ...one.services.flatMap((row) => row.tags)]))].sort()
    const filter = choice(t('itsTags'), [['', t('allTags')], ...tags.map((tag) => [tag, tag])], wanted, (tag) => act.go(tag ? `projects/${encodeURIComponent(tag)}` : 'projects'))
    return [searchBar(t('search'), cards.length, ...(tags.length ? [filter] : [])), cards.length ? box('div', 'card-grid', ...cards) : nothing('noMatch')]
  }

  const versionsPanel = (data) => {
    const rows = data.agents.flatMap(({ agent }) => {
      const read = (action) => data.readings.get(facts.readingKey(agent, action))?.output
      const { changes } = facts.capabilities(read('capabilities'))
      const { followed } = facts.declared(read('declared'))
      return facts.updates(read('updates')).map(({ name, state, since, night }) => {
        const isFollowed = followed.has(name)
        const verb = isFollowed ? 'hold' : 'follow'
        const take = state === 'newer' && changes.includes('update') ? button(t('update'), () => act.change({ name, agent }, `update ${name}`, 'update')) : ''
        const policy = isFollowed || changes.includes('follow') ? button(t(verb), () => act.change({ name, agent }, `${verb} ${name}`, verb)) : ''
        const last = night ? element('small', `${t(`night_${night.end}`)}${night.at === null ? '' : ` · ${when(night.at)}`}`, 'muted block-text') : ''
        return [element('b', name), element('span', t(`image_${state}`), `badge ${VERSION_BADGES[state]}`), since === null ? '—' : when(since), box('div', null, t(isFollowed ? 'atNight' : 'byHand'), last), agent, box('div', 'actions', take, policy)]
      })
    })
    return rows.length ? [panel(t('imageVersions'), table(t('imageVersions'), ['service', 'state', 'since', 'updatePolicy', 'agent', ''], rows), null, t('versionsNote'))] : []
  }

  // What runs on the hosts without Nidril: looking changes nothing.
  const foundPanels = (data) => {
    const hosts = data.agents.flatMap(({ agent }) => {
      const read = (action) => data.readings.get(facts.readingKey(agent, action))?.output
      const one = facts.found(read('found'))
      return one ? [{ agent, one, changes: facts.capabilities(read('capabilities')).changes, images: facts.declared(read('declared')).items.filter(({ kind }) => kind === 'image').map(({ name }) => name) }] : []
    })
    if (!hosts.length) return []
    const taking = ({ changes }, item) => item.why === 'ready' && changes.includes('adopt') && changes.includes('create')
    const containers = hosts.flatMap((host) => host.one.containers.map((item) => [
      box('div', null, element('b', item.name), element('small', [host.agent, item.engine, item.project].filter(Boolean).join(' · '), 'muted block-text')),
      element('span', t(item.isUp ? 'online' : 'unitStopped'), `badge ${item.isUp ? 'succeeded' : 'unknown'}`),
      box('div', null, item.image ? element('code', item.image) : '—', item.folder ? element('small', item.folder, 'muted block-text') : ''),
      taking(host, item) ? button(t('foundAdopt'), () => act.adopt({ agent: host.agent, item, images: host.images })) : t(`found_${item.why}`),
    ]))
    const units = hosts.flatMap(({ agent, one, changes }) => one.units.map(({ name, ports }) => [element('code', name), ports.join(', '), agent, changes.includes('mount') ? button(t('unitNew'), () => act.followUnit([agent], name), 'quiet') : '']))
    const taken = hosts.flatMap(({ agent, one }) => one.taken.map((run) => [element('b', run.name), element('span', t(run.isDone ? 'succeeded' : 'failed'), `badge ${run.isDone ? 'succeeded' : 'failed'}`), run.isDone ? t('foundKept').replace('{container}', run.container) : t(`took_${run.why ?? 'answer'}`), when(run.at), agent]))
    const missed = hosts.filter(({ one }) => one.missed.length).map(({ agent, one }) => element('p', `${agent} : ${t('foundMissed').replace('{engines}', one.missed.join(', '))}`, 'notice'))
    return [
      panel(t('found'), box('div', null, ...missed, table(t('found'), ['name', 'state', 'imageName', 'foundWhy'], containers, 'foundNone')), null, t('foundNote')),
      ...(taken.length ? [panel(t('foundTaken'), table(t('foundTaken'), ['name', 'state', 'foundWhy', 'seen', 'agent'], taken, 'noMatch'))] : []),
      ...(units.length ? [panel(t('foundUnits'), table(t('foundUnits'), ['unitName', 'ports', 'agent', 'commands'], units, 'noMatch'), null, t('foundUnitsNote'))] : []),
    ]
  }

  const servicesPage = (data, [wanted = '']) => {
    const fits = (texts, owner) => act.matches(texts) && (!wanted || owner === wanted)
    const known = new Set(data.rows.map((row) => row.name.toLowerCase()))
    const rows = data.rows.filter((row) => fits([row.name, row.title, ...row.tags, row.project, row.agent, row.kind, t(row.kind)], row.project))
    const tiles = serviceTiles(data.tiles).filter((tile) => !known.has(tile.name.toLowerCase()) && fits([tile.name, tile.project, tile.address], tile.project))
    const options = [['', t('allProjects')], ...data.projects.map((one) => [one.name, one.title])]
    const filter = choice(t('project'), options, wanted, (name) => act.go(name ? `services/${encodeURIComponent(name)}` : 'services'))
    const cards = [...rows.map(serviceCard), ...tiles.map(linkCard)]
    return [
      searchBar(t('search'), cards.length, filter),
      ...(data.rows.length ? [] : [element('p', t('neverMeasured'), 'notice calm')]),
      cards.length ? box('div', 'card-grid', ...cards) : nothing('noMatch'),
      ...versionsPanel(data),
      ...(wanted ? [] : foundPanels(data)),
    ]
  }

  const missing = () => [nothing('error404'), link(t('services'), '#services', 'quiet')]
  const pickService = (data, [agent, name]) => data.rows.find((row) => row.agent === agent && row.name === name) ?? null

  const journal = (text) => {
    const wanted = act.matches
    const lines = (text ?? '').split('\n').filter((line) => line && wanted([line]))
    const log = element('pre', lines.join('\n'), 'terminal')
    log.tabIndex = 0
    return lines.length ? log : nothing(text ? 'noMatch' : 'noJournal')
  }

  // The four questions anyone may ask about an application, without opening anything.
  const inShortPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const text = (...lines) => box('div', null, ...lines.filter(Boolean).map((line) => (typeof line === 'string' ? element('p', line) : line)))
    const scanned = read(`vulnerabilities ${row.name}`)
    const report = scanned === undefined ? null : facts.report(scanned)
    const isJoined = facts.signin(read('signin')).items.some((one) => one.name === row.name && one.join !== 'none')
    const reach = isUnrouted(data, row) ? t('unroutedNote') : report ? t({ public: 'whyPublic', private: 'whyPrivate', none: 'whyNone', unknown: 'whyUnknown' }[report.exposure]) : t('reachUnread')
    const { made } = row
    const origin = made?.image ? element('code', made.image) : made?.source ? outside(made.source, made.source) : null
    const parts = [t(row.kind), made?.database ? t('ownDatabase') : null, made?.cache ? t('cache') : null].filter(Boolean).join(' · ')
    const own = facts.followed(data.flaws, { application: row.name }).filter((one) => one.agent === row.agent)
    const open = own.filter(facts.isOpenFlaw)
    const people = [...new Set(open.map((one) => one.person).filter(Boolean))].sort()
    const keepers = facts.keepers(data.rules, row, data.agents.find((one) => one.agent === row.agent))
    const care = [keepers.length ? t('careRights').replace('{names}', keepers.join(', ')) : null, people.length ? t('careFlaws').replace('{names}', people.join(', ')) : null].filter(Boolean)
    const none = !report ? t('flawsUnread') : report.total ? t('flawsSettled') : t('flawsNone')
    const told = open.length ? `${count('flawsOpen', open.length)} ${t('flawsWorst').replace('{urgency}', t(`urgency_${open[0].urgency}`).toLocaleLowerCase(act.language()))}` : none
    const more = own.length ? link(t('followUp'), `#security/${encodeURIComponent(row.name)}`, 'quiet') : null
    const answers = [
      [t('askReach'), text(reach, isJoined ? t('withSignin') : null)],
      [t('askBuilt'), text(parts, origin)],
      [t('askCare'), text(...(care.length ? care : [t('careNobody')]))],
      [t('askFlaws'), text(told, report?.scanned ? `${t('lastScan')} ${when(report.scanned)}` : null, more)],
    ]
    return panel(t('inShort'), box('dl', 'questions', ...answers.map(([question, answer]) => box('div', null, element('dt', question), box('dd', null, answer)))))
  }

  const serviceBody = {
    summary: (row, data) => {
      const history = data.changes.filter((change) => change.agent === row.agent && change.name === row.name)
      return [
        inShortPanel(data, row),
        stats(
          stat('check', t('state'), stateBadge(row.state), t('measuredState')),
          stat('data', t('memory'), size(row.memory), t('usageNote')),
          stat('refresh', t('restarts'), String(shown(row.restarts)), t('usageNote')),
          stat('upload', t('version'), row.release.current?.slice(0, SHORT_REVISION) ?? '—', t('live')),
        ),
        ...trafficOf(data, row),
        ...audienceOf(data, row), ...speedOf(data, row),
        ...loadOf(data, row), ...publishedPanel(data, row), ...figuresPanel(data, row),
        box('div', 'split even', panel(t('configuration'), configuration(row)), recent(history, serviceHref(row, 'deployments'))),
      ]
    },
    deployments: (row, data) => {
      const history = data.changes.filter((change) => change.agent === row.agent && change.name === row.name)
      const { current, previous } = row.release
      const back = row.application && current && previous ? button(t('rollback'), () => act.goBack({ agent: row.agent, name: row.name, current, previous })) : null
      const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
      const plan = facts.declared(read('declared')).staged.get(row.name) ?? null
      const canStage = row.made?.kind === 'node' && facts.capabilities(read('capabilities')).changes.includes('stages')
      const settings = canStage ? button(t('stages'), () => act.stages({ agent: row.agent, name: row.name, plan })) : null
      const isHere = (one) => one.agent === row.agent && one.name === row.name
      const minutes = facts.declared(read('declared')).kept.get(row.name) ?? null
      const canKeep = row.made?.kind === 'node' && facts.capabilities(read('capabilities')).changes.includes('pages')
      const keeping = canKeep ? button(t('configure'), () => act.pages({ agent: row.agent, name: row.name, minutes })) : null
      const isKept = facts.keptPages(read('pages'), Date.now() / 1000).some((one) => one.name === row.name)
      const isBuilt = facts.capabilities(read('capabilities')).built.includes(row.name)
      const target = { agent: row.agent, name: row.name }
      const freezing = freezesOf(data).some(isHere) ? null : box('div', 'actions', button(t('publishNow'), () => act.publish(target), 'primary'), button(t('freeze'), () => act.freeze(target)))
      const published = isBuilt ? [...freezesPanel(data, isHere), buildsPanel(data, buildsOf(data).filter(isHere), freezing), ...buildJournal(data, isHere)] : []
      const shownBeside = previewsOf(data).filter(isHere)
      const besides = shownBeside.length ? [previewsPanel(data, shownBeside)] : []
      return [...pushPanel(data, row), ...readerPanel(data, row), ...forgeLinkPanel(data, row), ...published, ...besides, ...labelsPanel(data, row), ...hooksPanel(data, row), ...(canStage || plan ? [rolloutsPanel(data, isHere, settings)] : []), ...(canKeep || isKept ? [openPagesPanel(data, isHere, keeping)] : []), panel(t('changesMade'), changeTable(history), back)]
    },
    logs: (row, data) => {
      if (!row.readable) return [panel(t('logs'), nothing('notReadable'))]
      const reading = data.readings.get(facts.readingKey(row.agent, `logs ${row.unit}`))
      return [panel(t('logs'), journal(reading?.output), button(t('read'), () => act.read(row.agent, `logs ${row.unit}`)), t('logsMasked'))]
    },
    configuration: (row, data) => [
      panel(t('configuration'), configuration(row)),
      ...recipePanel(data, row),
      ...sleepPanel(data, row),
      ...answersPanel(data, row),
      ...copiesPanel(data, row),
      ...imagesPanel(data, row),
      ...variablesOf(data).filter((one) => !isOfForge(one) && one.agent === row.agent && ownerOf(one) === row.name).map((one) => variablesPanel(one, t(isOfPreviews(one) ? 'previewVariables' : 'secrets'))),
      ...borrowedPanel(data, row),
    ],
    tasks: (row, data) => {
      const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
      const { changes } = facts.capabilities(read('capabilities'))
      const rows = facts.declared(read('declared')).schedules.filter((one) => one.name === row.name).map(({ script, pace, isSuspended }) => {
        const unit = `nidril-job-${row.name}-${script}`
        const { state, at } = facts.lastRun(read(`inspect ${unit}`))
        const last = box('div', null, state === 'unmeasured' ? stateBadge(state) : element('span', t(state), `badge ${state}`), at === null ? '' : element('small', when(at), 'muted block-text'))
        const isWorker = pace === 'always'
        const verb = isWorker ? 'restart' : 'start'
        const word = isWorker ? 'restart' : 'runNow'
        const run = isWorker && isSuspended ? '' : button(t(word), () => act.change({ name: script, agent: row.agent }, `${verb} ${unit}`, word))
        const logs = button(t('logs'), () => act.read(row.agent, `logs ${unit}`))
        const stop = button(t('unschedule'), () => act.change({ name: script, agent: row.agent }, `unschedule ${row.name} ${script}`, 'unschedule'), 'danger')
        const turn = isSuspended ? 'resume' : 'suspend'
        const canSuspend = changes.includes('suspend') && pace !== 'never'
        const suspend = canSuspend ? button(t(`${turn}Task`), () => act.change({ name: script, agent: row.agent }, `${turn} ${row.name} ${script}`, `${turn}Task`)) : ''
        const paced = box('div', null, box('div', null, t(`pace_${pace}`)), isSuspended ? element('span', t('suspendedTask'), 'badge') : '')
        return [element('b', script), paced, last, box('div', 'actions', run, logs, suspend, stop)]
      })
      const isImage = row.made?.kind === 'dockerfile'
      const add = changes.includes('schedule') ? button(t('schedule'), () => act.schedule({ agent: row.agent, name: row.name, isImage })) : null
      const around = (when, none) => {
        const script = facts.declared(read('declared'))[when].get(row.name) ?? null
        const canChoose = facts.hasTasks(row.made?.kind) && changes.includes(when)
        if (!canChoose && !script) return []
        const choose = canChoose ? button(t(script ? 'configure' : 'before'), () => act.around({ agent: row.agent, name: row.name, when, script, isImage })) : ''
        const forget = canChoose && script ? button(t('unschedule'), () => act.change(row, `${when} ${row.name} none`, 'unschedule'), 'danger') : ''
        const shown = script ? box('p', 'panel-body', element('code', isImage ? `nidril.task.${script}` : `npm run ${script}`)) : nothing(none)
        return [panel(t(`${when}Title`), shown, box('div', 'actions', choose, forget), t(`${when}Note`))]
      }
      return [...around('before', 'noBefore'), ...around('after', 'noAfter'), panel(t('tasks'), table(t('tasks'), ['script', 'pace', 'lastRun', ''], rows, 'noTask'), add, t(isImage ? 'imageTasksNote' : 'tasksNote'))]
    },
    network: (row, data) => [...unroutedPanel(data, row), ...answeredPanel(data, row), ...(isUnrouted(data, row) ? [] : [...broughtPanel(data, row), ...vouchedPanel(data, row)]), panel(t('network'), pairs([[t('address'), isUnrouted(data, row) ? t('unroutedNow') : row.url ? outside(row.url, row.url) : '—'], [t('agent'), link(row.agent, '#network')]]))],
    data: (row, data) => [
      ...attachedPanel(data, row),
      ...mountedPanel(data, row), ...sharesPanel(data, row),
      ...(row.kind === 'database' ? [] : [panel(t('data'), typeof row.made?.database === 'boolean' ? pairs([[t('ownDatabase'), t(row.made.database ? 'yes' : 'no')], [t('cache'), t(row.made.cache ? 'yes' : 'no')]]) : nothing('notFromConsole'))]),
    ],
    permissions: (row, data) => {
      const agent = data.agents.find((one) => one.agent === row.agent)
      const rules = data.rules.filter((rule) => facts.reaches(rule, row, agent))
      const rows = rules.map((rule) => [element('b', rule.principal), badge(rule.effect), t(rule.verb), element('code', scopeText(rule))])
      return [panel(t('permissions'), table(t('permissions'), ['principal', 'effect', 'verb', 'scope'], rows), link(t('rights'), '#rights', 'quiet'))]
    },
  }

  const originOf = (made) => {
    if (made?.kind === 'image') return [[t('imageName'), made.image ? element('code', made.image) : '—']]
    return [
      [t('source'), made?.source ? outside(made.source, facts.repositoryPage(made.source)) : '—'],
      [t('branch'), shown(made?.branch)],
    ]
  }
  const configuration = (row) =>
    pairs([
      [t('project'), shown(row.project)],
      [t('environment'), shown(row.environment)],
      [t('kind'), t(row.kind)],
      [t('agent'), row.agent],
      [t('unit'), row.unit ? element('code', `${row.unit}.service`) : '—'],
      ...originOf(row.made),
    ])

  const changeTable = (list) =>
    table(t('changesMade'), ['service', 'action', 'agent', 'state', 'date', ''], list.map((change) => [
      element('b', change.name),
      t(change.verb),
      change.agent,
      badge(change.state),
      change.at ? when(change.at) : '—',
      button(t('detail'), () => act.detail(change.id)),
    ]))

  const servicePage = (data, [agent, name, tab = 'summary']) => {
    const row = pickService(data, [agent, name])
    if (!row) return missing()
    const tabs = SERVICE_TABS.filter((one) => one !== 'tasks' || row.kind === 'node')
    const active = tabs.includes(tab) ? tab : 'summary'
    const about = [row.title === row.name ? null : row.name, row.project, row.environment, t(row.kind), ...row.tags].filter(Boolean).join(' · ')
    const commands = row.managed ? ['restart', ['stopped', 'asleep'].includes(row.state) ? 'start' : 'stop'].map((verb) => button(t(verb), () => act.change(row, `${verb} ${row.unit}`, verb), verb === 'stop' ? 'danger' : '')) : []
    if (row.declared && row.kind === 'image') commands.push(button(t('update'), () => act.change(row, `update ${row.name}`, 'update')))
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const isGuarded = facts.declared(read('declared')).guarded.has(row.name)
    const guard = isGuarded ? 'unprotect' : 'protect'
    if (row.declared && facts.capabilities(read('capabilities')).changes.includes('protect')) commands.push(button(t(guard), () => act.change(row, `${guard} ${row.name}`, guard)))
    if (ROUTED.includes(row.kind) && row.declared && facts.capabilities(read('capabilities')).changes.includes('clone')) {
      const hosts = data.agents.map((one) => one.agent).filter((one) => facts.capabilities(data.readings.get(facts.readingKey(one, 'capabilities'))?.output).changes.includes('create'))
      const held = variablesOf(data).find((one) => one.agent === row.agent && one.application === row.name)
      if (hosts.length) commands.push(button(t('clone'), () => act.clone({ agent: row.agent, name: row.name, hosts, secrets: held?.variables ?? null })))
    }
    if (row.declared && !isGuarded) commands.push(button(t('remove'), () => act.change(row, `remove ${row.name}`, 'remove'), 'danger'))
    if (row.isNamed) commands.unshift(button(t('serviceRename'), () => act.nameService(row)))
    const head = box('div', 'service-head', initial(row.title), box('div', 'grow-text', box('p', 'service-title', element('strong', row.title), stateBadge(row.state), isGuarded ? element('span', t('guarded'), 'badge succeeded') : ''), element('p', about, 'muted')), box('div', 'actions', ...commands, measureButton()))
    const bar = box('nav', 'tabs shown', ...tabs.map((one) => {
      const node = link(t(one), serviceHref(row, one))
      if (one === active) node.setAttribute('aria-current', 'page')
      return node
    }))
    bar.setAttribute('aria-label', row.name)
    return [link(`← ${t('services')}`, '#services', 'quiet back'), head, bar, ...serviceBody[active](row, data)]
  }

  const versionRow = (label, revision, side) => {
    const name = box('span', null, element('b', t(label)), box('small', 'muted block-text', element('code', revision?.slice(0, SHORT_REVISION) ?? '—')))
    if (!side?.requests) return [name, side ? t('noRequest') : '—', '—', '—']
    return [name, String(side.requests), element('span', String(side.errors), `badge ${side.errors ? 'failed' : 'succeeded'}`), t('delays').replace('{median}', side.median).replace('{slowest}', side.slowest)]
  }
  const sequel = (one) => {
    if (one.held) return element('span', t(`held_${one.held}`), 'badge failed')
    if (one.minutes === null || one.since === null) return t('byHand')
    return `${t('notBefore')} ${when(one.since + one.minutes * MINUTE)}`
  }
  const rolloutsPanel = (data, isShown = () => true, extra = null) => {
    const now = Date.now() / 1000
    const list = data.agents.flatMap(({ agent }) => facts.rollouts(data.readings.get(facts.readingKey(agent, 'stages'))?.output, now).map((one) => ({ ...one, agent }))).filter(isShown)
    const shown = list.filter((one) => one.state !== 'idle').map((one) => {
      const title = element('h3', `${one.name} · ${one.agent}`)
      if (one.state === 'unread') return box('div', 'prose', title, element('span', t('rolloutUnread'), 'badge unknown'))
      const share = box('p', null, element('b', `${one.share} %`), ` ${t('visitorShare')} · `, sequel(one))
      const versions = table(`${t('rollouts')} · ${one.name}`, ['version', 'requests', 'errors', 'answerTime'], [versionRow('liveVersion', one.previous, one.live), versionRow('nextVersion', one.release, one.next)])
      const go = button(one.then === WHOLE ? t('advanceAll') : t('advanceTo').replace('{share}', one.then), () => act.advance(one), 'primary')
      return box('div', 'prose', title, share, meter(one.share), versions, box('div', 'actions', go, button(t('abandon'), () => act.abandon(one), 'danger')))
    })
    return panel(t('rollouts'), shown.length ? box('div', 'panel-body', ...shown) : nothing('noRollout'), extra, t('rolloutsNote'))
  }

  const openPagesPanel = (data, isShown, extra) => {
    const now = Date.now() / 1000
    const list = data.agents.flatMap(({ agent }) => facts.keptPages(data.readings.get(facts.readingKey(agent, 'pages'))?.output, now).map((one) => ({ ...one, agent }))).filter(isShown)
    const rows = list.filter((one) => one.state !== 'idle').map((one) => {
      if (one.state === 'unread') return [one.name, element('span', t('rolloutUnread'), 'badge unknown'), '—', '']
      const health = element('span', t(one.isGood ? 'answering' : 'held_silent'), `badge ${one.isGood ? 'succeeded' : 'failed'}`)
      return [element('code', one.release.slice(0, SHORT_REVISION)), health, when(one.until), button(t('drop'), () => act.drop(one), 'danger')]
    })
    return panel(t('openPages'), table(t('openPages'), ['previousVersion', 'state', 'keptUntil', ''], rows, 'noKeptPage'), extra, t('openPagesNote'))
  }

  const COPIED = ['node', 'dockerfile', 'compose']
  const COPY_BADGES = { good: 'succeeded', failing: 'failed', unread: 'unmeasured' }
  const copiesPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const copies = facts.declared(read('declared')).copied.get(row.name) ?? null
    const can = facts.capabilities(read('capabilities'))
    const canCopy = COPIED.includes(row.made?.kind) && can.changes.includes('copies')
    if (!copies && !canCopy) return []
    const who = { agent: row.agent, name: row.name }
    const change = canCopy ? button(t('configure'), () => act.copies({ ...who, copies })) : ''
    if (!copies) return [panel(t('cachedPages'), nothing('noCopies'), change || null, t('copiesNote'))]
    const again = can.hasCopies ? button(t('refreshPage'), () => act.refresh({ ...who, paths: copies.paths })) : ''
    const told = facts.pageCopies(read('copies'), Date.now() / 1000).find((one) => one.name === row.name)
    const state = told?.state ?? 'unread'
    const delay = Object.entries(COPY_DELAYS).find(([, seconds]) => seconds === copies.seconds)
    const shown = [
      [t('copyState'), element('span', t(`copies_${state}`), `badge ${COPY_BADGES[state]}`)],
      ...(told?.failed?.page ? [[t('lastFailure'), box('span', null, element('code', told.failed.page), ` · ${told.failed.status} · ${when(told.failed.since)}`)]] : []),
      [t('copyPages'), copies.paths.join(', ')],
      [t('copyDelay'), delay ? t(delay[0]) : `${copies.seconds} s`],
      [t('copiesMade'), told?.made ?? '—'],
      [t('copyCall'), element('code', 'POST /hooks/pages')],
    ]
    return [panel(t('cachedPages'), pairs(shown), box('div', 'actions', again, change), t('copiesNote'))]
  }

  const IMAGE_ROUTE = '/_nidril/image'
  const RESIZED = ['site', 'node', 'dockerfile', 'compose']
  const imagesPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const sizes = facts.declared(read('declared')).resized.get(row.name) ?? null
    const canResize = RESIZED.includes(row.made?.kind) && facts.capabilities(read('capabilities')).changes.includes('images')
    if (!sizes && !canResize) return []
    const change = canResize ? button(t('configure'), () => act.images({ agent: row.agent, name: row.name, sizes })) : null
    if (!sizes) return [panel(t('images'), nothing('noImages'), change, t('imagesNote'))]
    const width = sizes.widths.split(',')[0]
    const shown = [
      [t('widths'), sizes.widths.replaceAll(',', ', ')],
      [t('qualities'), sizes.qualities.replaceAll(',', ', ')],
      [t('imageOrigins'), sizes.origins.join(', ') || t('onlyItself')],
      [t('imageAddress'), element('code', `${IMAGE_ROUTE}?url=/photo.jpg&w=${width}`)],
    ]
    return [panel(t('images'), pairs(shown), change, t('imagesNote'))]
  }

  const lasting = (seconds) => {
    if (seconds === null) return '—'
    return seconds < MINUTE ? `${seconds} s` : `${Math.floor(seconds / MINUTE)} min ${String(seconds % MINUTE).padStart(2, '0')} s`
  }

  // In the largest unit that says it whole, as the language writes it.
  const held = (seconds) => {
    const [unit, length] = [['day', 86400], ['hour', 3600], ['minute', MINUTE], ['second', 1]].find(([, size]) => seconds % size === 0)
    return new Intl.NumberFormat(document.documentElement.lang, { style: 'unit', unit, unitDisplay: 'long' }).format(seconds / length)
  }

  const buildsOf = (data) => {
    const now = Date.now() / 1000
    return data.agents
      .flatMap(({ agent }) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).built.flatMap((name) =>
        facts.builds(data.readings.get(facts.readingKey(agent, `builds ${name}`))?.output, now).map((one) => ({ ...one, agent, name }))))
      .sort((a, b) => (b.asked ?? 0) - (a.asked ?? 0))
  }

  // What a push, a content or an operator published, with the journal asked for.
  const HALTABLE = ['queued', 'running']
  const REBUILDABLE = ['failed', 'cancelled']
  const steer = (one) => {
    const verb = (HALTABLE.includes(one.state) && 'halt') || (REBUILDABLE.includes(one.state) && 'rebuild')
    return verb ? button(t(verb), () => act.steer({ ...one, verb })) : ''
  }

  const freezesOf = (data) => {
    const now = Date.now() / 1000
    return data.agents.flatMap(({ agent }) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).built.flatMap((name) => {
      const found = facts.freeze(data.readings.get(facts.readingKey(agent, `builds ${name}`))?.output, now)
      return found ? [{ ...found, agent, name }] : []
    }))
  }
  const freezesPanel = (data, isShown = () => true) => {
    const rows = freezesOf(data).filter(isShown).map((one) => [link(one.name, serviceHref(one, 'deployments')), one.reason, when(one.until), button(t('thaw'), () => act.thaw(one))])
    return rows.length ? [panel(t('frozen'), table(t('frozen'), ['service', 'freezeReason', 'freezeEnd', ''], rows, 'noPublication'), null, t('frozenNote'))] : []
  }
  const buildsPanel = (data, list, extra = null) => {
    const rows = list.slice(0, SHOWN_BUILDS).map((one) => [
      box('span', null, link(one.name, serviceHref(one, 'deployments')), element('small', one.agent, 'muted block-text')),
      one.commit ? element('code', one.commit.slice(0, SHORT_REVISION)) : '—',
      one.preview ? box('span', null, element('small', `${t('preview_place')} `, 'muted'), element('code', one.preview)) : t('live'),
      element('span', t(`build_${one.state}`), `badge ${BUILD_BADGES[one.state]}`),
      lasting(one.seconds),
      one.asked === null ? '—' : when(one.asked),
      box('div', 'actions', button(t('journal'), () => act.readBuild(one)), steer(one)),
    ])
    return panel(t('publications'), table(t('publications'), ['service', 'version', 'destination', 'state', 'duration', 'date', ''], rows, 'noPublication'), extra, t('publicationsNote'))
  }

  // It is drawn again by itself as lines come, so that the rest of the page, and
  // what is being typed in it, stays as it is.
  const watchPanel = (run) => {
    const state = element('span')
    state.setAttribute('role', 'status')
    const steps = box('ol', 'build-steps')
    const end = element('p', null, 'note')
    const log = element('pre', null, 'terminal')
    log.tabIndex = 0
    log.setAttribute('aria-label', t('journal'))
    log.addEventListener('scroll', () => {
      run.top = log.scrollTop
      run.isAtEnd = log.scrollHeight - log.scrollTop - log.clientHeight < AT_END
    })
    const filter = element('input')
    filter.type = 'search'
    filter.autocomplete = 'off'
    filter.placeholder = t('search')
    filter.setAttribute('aria-label', `${t('search')} · ${t('journal')}`)
    filter.value = run.words
    filter.addEventListener('input', () => {
      run.words = filter.value
      run.draw()
    })
    const turn = (node, key) => node.addEventListener('click', () => {
      run[key] = !run[key]
      run.draw()
    })
    const errors = button(t('errorsOnly'), () => {})
    const hold = button('', () => {})
    turn(errors, 'isErrorsOnly')
    turn(hold, 'isPaused')
    const said = (line) => (typeof line === 'string' ? line : t('linesMissed').replace('{n}', String(line.missed)))
    const save = button(t('download'), () => act.save(`${run.name}-${run.id}.log`, run.lines.map(said).join('\n')))
    run.draw = () => {
      const now = Math.floor(Date.now() / MILLISECONDS)
      const isOver = facts.isWatchOver(run)
      const shown = facts.watchedLines(run)
      const stopped = facts.stoppedAt(run)
      const digest = facts.buildDigest(run)
      state.className = `badge ${BUILD_BADGES[run.state]}`
      state.textContent = t(`build_${run.state}`)
      steps.replaceChildren(...run.steps.map((one) => box('li', null, element('span', t(`step_${one.name}`)), element('span', t(one.state), `badge ${one.state}`), element('small', lasting(Math.max(0, (one.over ?? now) - one.begun)), 'muted'))))
      steps.hidden = !run.steps.length
      end.textContent = stopped ? t('stoppedAt').replace('{step}', t(`step_${stopped}`)) : digest ? `${t('buildDigest')} : ${digest}` : ''
      end.hidden = !end.textContent
      errors.setAttribute('aria-pressed', String(run.isErrorsOnly))
      hold.textContent = t(run.isPaused ? 'resumeWatch' : 'pauseWatch')
      hold.hidden = isOver
      save.hidden = !run.lines.length
      log.textContent = shown.map(said).join('\n') || t(run.lines.length ? 'noMatch' : 'noJournal')
      log.scrollTop = run.isAtEnd ? log.scrollHeight : run.top
    }
    run.draw()
    // It has no height until it is on the page.
    requestAnimationFrame(() => run.draw())
    run.node = panel(`${t('journal')} · ${run.name} #${run.id}`, box('div', null, steps, end, log), box('div', 'actions', state, filter, errors, hold, save), t('logsMasked'))
    return run.node
  }

  const buildJournal = (data, isHere) => {
    const run = act.watched()
    if (run) return isHere(run) ? [watchPanel(run)] : []
    const found = [...data.readings]
      .filter(([key]) => / build [a-z][a-z0-9-]* \d+$/.test(key))
      .map(([key, reading]) => { const [agent, , name, id] = key.split(' '); return { agent, name, id, reading } })
      .filter(isHere)
      .sort((a, b) => b.reading.id - a.reading.id)[0]
    if (!found) return []
    const { name, id, reading } = found
    const save = button(t('download'), () => act.save(`${name}-${id}.log`, reading.output))
    return [panel(`${t('journal')} · ${name} #${id}`, journal(reading.output), save, t('logsMasked'))]
  }

  // What bears the same label goes live in one go, on whatever host it is.
  const togetherPanel = (data) => {
    const run = act.together()
    const isRunning = run?.results.some((one) => one.state === 'running') ?? false
    const rows = facts.labelled(data).map((group) => {
      const names = element('span', group.members.map(({ name, agent }) => `${name} · ${agent}`).join(', '))
      const ends = run?.label === group.label ? box('div', null, ...run.results.map((one) => box('p', null, element('span', `${one.name} `), element('span', t(one.state), `badge ${one.state}`)))) : '—'
      return [element('b', group.label), names, ends, isRunning ? '' : button(t('publishNow'), () => act.publishTogether(group))]
    })
    return rows.length ? [panel(t('together'), table(t('together'), ['label', 'services', 'outcome', ''], rows), null, t('togetherNote'))] : []
  }

  const labelsPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const labels = facts.declared(read('declared')).labels.get(row.name) ?? []
    const canChange = Boolean(row.made?.source) && facts.capabilities(read('capabilities')).changes.includes('label')
    if (!canChange && !labels.length) return []
    const choose = canChange ? button(t('configure'), () => act.label({ agent: row.agent, name: row.name, labels })) : null
    const body = labels.length ? box('p', 'panel-body tags', ...labels.map((label) => element('span', label))) : nothing('noLabel')
    return [panel(t('labels'), body, choose, t('labelsNote'))]
  }

  const deploymentsPage = (data) => {
    const list = data.changes.filter((change) => act.matches([change.name, change.agent, t(change.verb), t(change.state)]))
    const total = (...states) => String(data.changes.filter((change) => states.includes(change.state)).length)
    return [
      stats(
        stat('check', t('usualTime'), lasting(facts.usualTime(buildsOf(data))), t('usualTimeNote')),
        stat('clock', t('running'), total('running', 'queued'), t('activeJobsNote')),
        stat('shield', t('awaiting_approval'), total('awaiting_approval'), t('changesNote')),
        stat('warning', t('failed'), total('failed', 'unknown'), t('verify')),
      ),
      ...freezesPanel(data),
      buildsPanel(data, buildsOf(data).filter((one) => act.matches([one.name, one.agent, one.commit ?? '', one.preview ?? '', t(`build_${one.state}`)]))),
      ...buildJournal(data, () => true),
      ...togetherPanel(data),
      rolloutsPanel(data),
      searchBar(t('search'), list.length),
      box('section', 'panel', changeTable(list)),
    ]
  }

  const bricksPanel = (data) => {
    const hosts = data.agents.filter(({ agent }) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes.includes('create'))
    const choicesOf = ({ agent }) => ROLES.map(({ role, tools }) => {
      const used = facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output).bricks.get(role) ?? null
      const target = { name: t(`role_${role}`), agent }
      const verbOf = () => (used ? 'swap' : 'use')
      const options = tools.map((tool) => {
        const isUsed = tool.name === used
        const command = isUsed ? button(t('remove'), () => act.change(target, `remove ${role}`, 'remove'), 'danger') : button(t(verbOf()), () => act.change(target, `use ${role} ${tool.name}`, verbOf()))
        const about = box('div', null, element('b', tool.name), element('small', t(tool.note), 'muted block-text'))
        return [about, isUsed ? t('used') : '—', command]
      })
      return box('div', 'prose', element('h3', `${t(`role_${role}`)} · ${agent}`), element('p', t(`role_${role}Help`), 'muted'), table(`${t(`role_${role}`)} · ${agent}`, ['tool', 'state', ''], options))
    })
    return panel(t('bricks'), box('div', 'panel-body', ...(hosts.length ? hosts.flatMap(choicesOf) : [nothing('noBrickHost')])), null, t('bricksNote'))
  }

  const probesPanel = (data) => {
    const now = Date.now() / 1000
    const rows = data.agents.flatMap(({ agent }) => {
      const reading = data.readings.get(facts.readingKey(agent, 'probes'))
      const { tool, at, items } = facts.probes(reading?.output, now)
      const { watched } = facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output)
      const named = (item) => {
        const one = watched.find(({ name }) => name === item.name)
        if (!one) return element('b', item.name)
        const remove = button(t('watchRemove'), () => act.change({ name: one.name, agent }, `remove ${one.name}`, 'watchRemove'), 'quiet')
        return box('div', null, element('b', one.name), element('small', one.address, 'muted block-text'), remove)
      }
      const stateOf = (item) => (item.isEnding ? box('div', null, badge(PROBE_BADGES[item.state]), element('span', t('watchEnding'), 'badge awaiting_approval')) : badge(PROBE_BADGES[item.state]))
      return items.map((item) => [named(item), stateOf(item), item.latency === null ? '—' : `${item.latency} ms`, item.share === null ? '—' : `${percent(item.share)} (${item.count})`, at === null ? '—' : when(at), `${tool ?? '—'} · ${agent}`])
    })
    const canWatch = (agent) => {
      const made = facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output)
      return made.bricks.has('probes') && facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes.includes('create')
    }
    const hosts = data.agents.map(({ agent }) => agent).filter(canWatch)
    const cut = data.agents.filter(({ agent }) => facts.probes(data.readings.get(facts.readingKey(agent, 'probes'))?.output, now).isCut)
    const tools = box('div', 'actions', ...(hosts.length ? [button(t('watchNew'), () => act.watchAddress(hosts))] : []), link(t('bricks'), '#catalogue', 'quiet'))
    const shown = panel(t('role_probes'), table(t('role_probes'), ['service', 'state', 'latency', 'answered', 'seen', 'tool'], rows, 'noProbe'), tools, t('role_probesHelp'))
    return cut.length ? box('div', null, ...cut.map(({ agent }) => element('p', `${agent} · ${t('watchCut')}`, 'notice')), shown) : shown
  }

  // What sleeps is not watched, and a database has no page to answer with.
  const canBeShown = (made, item) => item.kind !== 'database' && !made.sleeping.has(item.name)

  const statusPagesPanel = (data) => {
    const canOf = (agent) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes
    const hosts = data.agents.map(({ agent }) => agent).filter((agent) => canOf(agent).includes('announce'))
    if (!hosts.length) return []
    const rows = hosts.flatMap((agent) => {
      const made = facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output)
      return made.statusPages.map(({ name, applications }) => {
        const route = made.routes.get(name) ?? { domain: null, isPublic: false }
        const row = { name, agent }
        const left = [...made.items.filter((item) => canBeShown(made, item)), ...made.watched].map((item) => item.name).filter((one) => !applications.includes(one))
        const off = applications.map((one) => button(`${t('withdraw')} ${one}`, () => act.change(row, `withdraw ${name} ${one}`, 'withdraw')))
        const add = left.length ? [button(t('announce'), () => act.announce({ agent, name, applications: left }))] : []
        const move = button(t('route'), () => act.route({ agent, name, kind: 'status', ...route, mayPublish: canOf(agent).includes('public') }))
        const remove = button(t('removeVariable'), () => act.change(row, `remove ${name}`, 'remove'), 'danger')
        const address = box('div', null, element('code', route.domain ?? t('defaultAddress')), element('small', t(route.isPublic ? 'reach_public' : 'reach_private'), 'muted block-text'))
        return [element('b', name), applications.join(', ') || '—', address, agent, box('div', 'actions', ...add, move, ...off, remove)]
      })
    })
    const create = button(t('newStatusPage'), () => act.newStatusPage(hosts))
    return [panel(t('statusPages'), table(t('statusPages'), ['name', 'services', 'address', 'agent', 'commands'], rows, 'noStatusPage'), create, t('statusPagesNote'))]
  }

  const signinPanel = (data) => {
    const rows = data.agents.flatMap(({ agent }) => {
      const { tool, address, items } = facts.signin(data.readings.get(facts.readingKey(agent, 'signin'))?.output)
      return items.map((item) => [element('b', item.name), element('span', t(`join_${item.join}`), `badge ${JOIN_BADGES[item.join]}`), address ?? '—', `${tool ?? '—'} · ${agent}`])
    })
    return panel(t('role_signin'), table(t('role_signin'), ['service', 'access', 'address', 'tool'], rows, 'noSignin'), link(t('bricks'), '#catalogue', 'quiet'), t('signinNote'))
  }

  const portalPanel = (data) => {
    const made = data.agents.map(({ agent }) => ({ agent, can: facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes, ...facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output) }))
    const hosts = made.filter((one) => one.can.includes('create') && one.bricks.has('signin'))
    const rows = hosts.flatMap(({ agent, can, portals, links, routes, among }) => {
      const remove = (name) => button(t('removeVariable'), () => act.change({ name, agent }, `remove ${name}`, 'remove'), 'danger')
      const pages = portals.map((name) => {
        const route = routes.get(name) ?? { domain: null, isPublic: false }
        const move = button(t('route'), () => act.route({ agent, name, kind: 'portal', ...route, mayPublish: can.includes('public') }))
        const address = box('div', null, element('code', route.domain ?? t('defaultAddress')), element('small', t(route.isPublic ? 'reach_public' : 'reach_private'), 'muted block-text'))
        return [element('b', name), address, t('everyoneIn'), agent, box('div', 'actions', move, remove(name))]
      })
      const shownLinks = links.map(({ name, address }) => [element('b', name), element('code', address), (among.get(name) ?? []).join(', ') || t('everyoneIn'), agent, box('div', 'actions', remove(name))])
      return [...pages, ...shownLinks]
    })
    const names = hosts.map(({ agent }) => agent)
    const tools = names.length ? box('div', 'actions', button(t('newPortal'), () => act.newPortal(names)), button(t('portalLink'), () => act.portalLink(names))) : link(t('bricks'), '#catalogue', 'quiet')
    return panel(t('portals'), table(t('portals'), ['name', 'address', 'access', 'agent', 'commands'], rows, 'noPortal'), tools, t('portalsNote'))
  }

  const metricsPanel = (data) => {
    const rows = data.agents.flatMap(({ agent }) => {
      const { tool, at, items } = facts.metrics(data.readings.get(facts.readingKey(agent, 'metrics'))?.output)
      return items.map((item) => [element('b', t(MEASURE_NAMES[item.name])), percent(item.now), percent(item.average), percent(item.most), at === null ? '—' : when(at), `${tool ?? '—'} · ${agent}`])
    })
    return panel(t('role_metrics'), table(t('role_metrics'), ['name', 'atReading', 'dayAverage', 'dayMost', 'seen', 'tool'], rows, 'noMetrics'), link(t('bricks'), '#catalogue', 'quiet'), t('role_metricsHelp'))
  }

  const isFailing = (item) => item.share !== null && item.share >= ERROR_SHARE
  const failures = (item) => element('span', item.share ? `${number(item.failed)} · ${item.share} %` : '0', isFailing(item) ? 'badge failed' : null)
  const duration = (item) => (item.late === null ? '—' : `${number(item.late)} ms`)
  const LOADS = [['cpu', 'processor', percent], ['memory', 'memory', size]]
  const loadsOf = (data, agent) => facts.metrics(data.readings.get(facts.readingKey(agent, 'metrics'))?.output)

  const loadsPanel = (data) => {
    const rows = data.agents.flatMap(({ agent }) => {
      const { at, loads } = loadsOf(data, agent)
      return loads.flatMap((one) => LOADS.map(([kind, word, told]) => [link(one.name, serviceHref({ agent, name: one.name })), t(word), told(one[kind].now), told(one[kind].average), told(one[kind].most), at === null ? '—' : when(at), agent]))
    })
    return panel(t('appLoads'), table(t('appLoads'), ['service', 'name', 'atReading', 'dayAverage', 'dayMost', 'seen', 'agent'], rows, 'noAppLoads'), null, t('appLoadsNote'))
  }

  const overDay = (title, { hours, now }, told) => {
    const most = Math.max(...hours, 1)
    return plotted(title, t('perHour'), hours.map((value) => (value === null ? null : (value / most) * PERCENT)), told(now), [told(Math.ceil(most)), '', '0'], 'day')
  }

  const loadOf = (data, row) => {
    const one = loadsOf(data, row.agent).loads.find(({ name }) => name === row.name)
    if (!one) return []
    const known = LOADS.filter(([kind]) => one[kind].hours)
    const graphs = known.length ? [box('div', 'series-pair', ...known.map(([kind, word, told]) => overDay(t(word), one[kind], told)))] : []
    const details = pairs(LOADS.flatMap(([kind, word, told]) => [[`${t(word)} · ${t('dayAverage')}`, told(one[kind].average)], [`${t(word)} · ${t('dayMost')}`, told(one[kind].most)]]))
    return [panel(t('appLoads'), box('div', null, ...graphs, details), graphs.length ? graphChoice() : null, t('appLoadsNote'))]
  }

  const figuresPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const { indicated, joined } = facts.declared(read('declared'))
    const list = indicated.filter(({ name }) => name === row.name)
    const canChange = facts.capabilities(read('capabilities')).changes.includes('indicate')
    const canShow = canChange && ROUTED.includes(row.made?.kind) && row.made.kind !== 'site' && joined.has(row.name)
    if (!list.length && !canShow) return []
    const rows = list.map(({ label, path, field, variable }) => [element('b', label), element('code', path), element('code', field), variable ? element('code', variable) : '—',
      canChange ? button(t('removeVariable'), () => act.change(row, `unindicate ${row.name} ${label}`, 'unindicate'), 'danger') : ''])
    return [panel(t('figures'), table(t('figures'), ['name', 'figurePath', 'figureField', 'figureVariable', ''], rows, 'noFigures'), canShow && list.length < facts.MOST_FIGURES ? button(t('figureNew'), () => act.showFigure({ agent: row.agent, name: row.name })) : null, t('figuresNote'))]
  }
  const RULE_BADGES = { ok: 'succeeded', firing: 'failed', unknown: 'unknown' }
  const RULE_UNITS = { rate: ' / min', share: ' %', average: '', maximum: '' }
  const ruleWords = ({ how, measure, whole, window, side, bound }) => [
    element('span', `${t(`rule_${how}`)} · `), element('code', measure), ...(whole ? [element('span', ` ${t('ruleOfWord')} `), element('code', whole)] : []),
    element('span', ` · ${held(Number.parseInt(window, 10) * 60)} · ${t(`rule_${side}`)} ${Number(bound).toLocaleString(document.documentElement.lang)}${RULE_UNITS[how]}`),
  ]
  const rulesPanel = (data, row, can) => {
    const list = facts.declared(data.readings.get(facts.readingKey(row.agent, 'declared'))?.output).ruled.filter(({ name }) => name === row.name)
    const states = loadsOf(data, row.agent).rules.filter(({ name }) => name === row.name)
    const canRule = can.changes.includes('rule') && can.canForesee
    const rows = list.map(({ label, rule }) => {
      const told = states.find((one) => one.label === label)
      const state = told?.state ?? 'unknown'
      const now = (told?.value ?? null) === null ? '—' : `${told.value.toLocaleString(document.documentElement.lang)}${RULE_UNITS[rule.how]}`
      return [element('b', label), element('span', t(`ruled_${state}`), `badge ${RULE_BADGES[state]}`), now, box('div', null, ...ruleWords(rule)),
        canRule ? button(t('removeVariable'), () => act.change(row, `unrule ${row.name} ${label}`, 'unrule'), 'danger') : '']
    })
    return panel(t('rules'), table(t('rules'), ['name', 'state', 'ruleNow', 'ruleSays', ''], rows, 'noRules'), canRule ? button(t('ruleNew'), () => act.ruleMeasure({ agent: row.agent, name: row.name })) : null, t('rulesNote'))
  }
  const PUBLISHED_BADGES = { ok: 'succeeded', over: 'failed', silent: 'failed', unknown: 'unknown' }
  const publishedPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const can = facts.capabilities(read('capabilities'))
    const path = facts.declared(read('declared')).scraped.get(row.name) ?? null
    const canChange = ROUTED.includes(row.made?.kind) && row.made.kind !== 'site' && can.changes.includes('scrape')
    if (!path && !(canChange && read('metrics'))) return []
    const told = loadsOf(data, row.agent).published.find(({ name }) => name === row.name)
    const state = told?.state ?? 'unknown'
    const said = path
      ? pairs([[t('scrapePath'), element('code', path)], [t('state'), element('span', t(`scrape_${state}`), `badge ${PUBLISHED_BADGES[state]}`)], [t('scrapeCount'), told ? `${number(told.count)} / ${number(told.limit)}` : '—'], [t('scrapeQuery'), element('code', `{application="${row.name}"}`)]])
      : nothing('noScrape')
    const change = path ? button(t('unscrape'), () => act.change(row, `unscrape ${row.name}`, 'unscrape'), 'quiet') : button(t('scrape'), () => act.scrape({ agent: row.agent, name: row.name }))
    return [panel(t('scraped'), said, canChange ? change : null, t('scrapedNote')), ...(path ? [rulesPanel(data, row, can)] : [])]
  }

  const requestsOf = (data, agent) => facts.requests(data.readings.get(facts.readingKey(agent, 'requests'))?.output)

  const trafficPanel = (data) => {
    const rows = data.agents.flatMap(({ agent }) => {
      const { at, items } = requestsOf(data, agent)
      return items.map((item) => [link(item.name, serviceHref({ agent, name: item.name })), number(item.total), failures(item), number(item.refused), duration(item), size(item.bytes), at === null ? '—' : when(at), agent])
    })
    return panel(t('visits'), table(t('visits'), ['service', 'requests', 'errors', 'refusedAnswers', 'lateAnswers', 'sentBytes', 'seen', 'agent'], rows, 'noVisits'), null, t('visitsNote'))
  }

  const trafficOf = (data, row) => {
    const { items } = requestsOf(data, row.agent)
    const item = items.find((one) => one.name === row.name)
    if (!item) return []
    const details = pairs([[t('errors'), failures(item)], [t('refusedAnswers'), number(item.refused)], [t('lateAnswers'), duration(item)], [t('sentBytes'), size(item.bytes)]])
    const graphs = item.hours && item.errors ? [box('div', 'series-pair', counted(t('requests'), t('perHour'), item.hours, item.total), counted(t('errors'), t('perHour'), item.errors, item.failed))] : []
    return [panel(t('visits'), box('div', null, ...graphs, details), graphs.length ? graphChoice() : null, t('visitsNote'))]
  }

  const SPEEDS = [['main', 'speedMain', (value) => `${(value / MILLISECONDS).toFixed(1)} s`], ['gesture', 'speedGesture', (value) => `${number(value)} ms`], ['moved', 'speedMoved', (value) => (value / MILLISECONDS).toFixed(2)]]
  const GRADE_BADGES = { good: 'succeeded', fair: 'unknown', poor: 'failed' }
  const speedsOf = (data, agent) => facts.speeds(data.readings.get(facts.readingKey(agent, 'speed'))?.output)
  const graded = (one, kind, told) => {
    const grade = facts.speedGrade(kind, one[kind])
    return grade === null ? '—' : element('span', `${told(one[kind])} · ${t(`speed_${grade}`)}`, `badge ${GRADE_BADGES[grade]}`)
  }

  const speedPanel = (data) => {
    const rows = data.agents.flatMap(({ agent }) => speedsOf(data, agent).map((one) => [link(one.name, serviceHref({ agent, name: one.name })), ...SPEEDS.map(([kind, , told]) => graded(one, kind, told)), number(one.visits), agent]))
    return panel(t('speed'), table(t('speed'), ['service', ...SPEEDS.map(([, word]) => word), 'speedVisits', 'agent'], rows, 'noSpeed'), null, t('speedNote'))
  }

  const pushPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const { pushed, keys, routes } = facts.declared(read('declared'))
    const branch = pushed.get(row.name)
    if (!branch) return []
    const host = routes.get(row.name)?.domain ?? (row.url ? new URL(row.url).hostname : row.agent)
    const address = `ssh://nidril-push@${host}/${row.name}`
    const canChange = facts.capabilities(read('capabilities')).changes.includes('push')
    const rows = keys.filter((one) => one.name === row.name).map(({ label, kind }) => [element('b', label), element('code', kind), canChange ? box('div', 'actions', button(t('unkey'), () => act.change(row, `unkey ${row.name} ${label}`, 'unkey'), 'danger')) : ''])
    const ways = pairs([[t('pushCommit'), element('code', `git push ${address} ${branch}`)], [t('pushFolder'), element('code', `nidril-deploy ${address} ${branch}`)]])
    const allow = canChange ? button(t('allowKey'), () => act.allowKey({ agent: row.agent, name: row.name })) : null
    return [panel(t('pushed'), ways, null, t('pushedNote')), panel(t('pushKeys'), table(t('pushKeys'), ['keyLabel', 'kind', ''], rows, 'noKey'), allow, t('pushKeysNote'))]
  }

  // How a private repository is read: a key the forge has to know, and a forge the
  // host has to know.
  const FORGE_BADGES = { known: 'succeeded', trusted: 'succeeded', seen: 'failed', unseen: 'unknown' }
  const readerPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const reader = facts.declared(read('declared')).readers.get(row.name)
    if (!reader) return []
    const { key, isNone, forge } = reader
    const canChange = facts.capabilities(read('capabilities')).changes.includes('reader')
    const target = { agent: row.agent, name: row.name }
    const shown = key ? element('code', `${key} nidril-${row.name}`) : t(isNone ? 'readerNone' : 'readerAwaited')
    const place = key && row.made?.source ? [[t('readerPlace'), outside(t('readerAdd'), facts.deployKeys(row.made.source))]] : []
    const state = pairs([[t('readerKey'), shown], ...place, [t('readerForge'), box('span', null, `${forge.host} `, element('span', t(`forge_${forge.state}`), `badge ${FORGE_BADGES[forge.state]}`))]])
    const changes = [
      forge.state === 'seen' ? button(t('trustForge'), () => act.trustForge({ ...target, forge }), 'primary') : null,
      forge.state === 'trusted' ? button(t('distrustForge'), () => act.changeExplained(target, 'distrustForge', `distrust ${row.name}`)) : null,
      button(t(isNone ? 'readerMake' : 'readerReplace'), () => act.changeExplained(target, isNone ? 'readerMake' : 'readerReplace', `reader ${row.name} new`)),
      isNone ? null : button(t('readerRemove'), () => act.changeExplained(target, 'readerRemove', `reader ${row.name} none`), 'danger'),
    ]
    return [panel(t('readerTitle'), state, canChange ? box('div', 'actions', ...changes.filter(Boolean)) : null, t('readerNote'))]
  }

  // What makes a push publish: the forge calls an address, with a secret both know.
  const forgeLinkPanel = (data, row) => {
    const one = variablesOf(data).find((found) => found.agent === row.agent && found.application === `${row.name}${OF_WEBHOOK}`)
    if (!one || !row.made?.source) return []
    const route = facts.declared(data.readings.get(facts.readingKey(row.agent, 'declared'))?.output).routes.get(row.name)
    const host = isUnrouted(data, row) ? null : route?.domain ?? (row.url ? new URL(row.url).hostname : null)
    const isLinked = one.variables.includes(WEBHOOK_SECRET)
    const settings = facts.webhookSettings(row.made.source)
    const join = one.key && host ? button(t(isLinked ? 'forgeRelink' : 'forgeLink'), () => act.linkForge({ agent: row.agent, key: one.key, application: one.application, name: row.name, host, settings })) : null
    const state = pairs([[t('state'), element('span', t(isLinked ? 'forgeLinked' : 'forgeUnlinked'), `badge ${isLinked ? 'succeeded' : ''}`)], [t('source'), outside(row.made.source, facts.repositoryPage(row.made.source))]])
    return [panel(t('forgeLinkTitle'), state, join, t(host ? 'forgeLinkNote' : 'hookNeedsAddress'))]
  }

  const recipePanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const given = facts.declared(read('declared')).recipes.get(row.name) ?? {}
    const settings = facts.RECIPES[row.made?.kind] ?? []
    const canChange = settings.length > 0 && facts.capabilities(read('capabilities')).changes.includes('recipe')
    if (!canChange && !Object.keys(given).length) return []
    const choose = canChange ? button(t('configure'), () => act.recipe({ agent: row.agent, name: row.name, settings, given })) : null
    const names = settings.length ? settings : Object.keys(given)
    return [panel(t('recipe'), pairs(names.map((name) => [t(`recipe_${name}`), given[name] ? element('code', given[name].replaceAll(',', ', ')) : t(`usual_${name}`)])), choose, t('recipeNote'))]
  }

  // Who may publish by calling an address. It was shown once, and is not known here.
  const hooksPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const { hooks, routes } = facts.declared(read('declared'))
    const own = hooks.filter((one) => one.name === row.name)
    const canChange = Boolean(row.made?.source) && facts.capabilities(read('capabilities')).changes.includes('hook')
    if (!canChange && !own.length) return []
    const host = isUnrouted(data, row) ? null : routes.get(row.name)?.domain ?? (row.url ? new URL(row.url).hostname : null)
    const add = canChange && host ? button(t('addHook'), () => act.addHook({ agent: row.agent, name: row.name, host })) : null
    const rows = own.map(({ label }) => [element('b', label), canChange ? box('div', 'actions', button(t('unhook'), () => act.change(row, `unhook ${row.name} ${label}`, 'unhook'), 'danger')) : ''])
    return [panel(t('hooks'), table(t('hooks'), ['hookLabel', 'commands'], rows, 'noHook'), add, t(canChange && !host ? 'hookNeedsAddress' : 'hooksNote'))]
  }

  // Who may come at all: those to whom the authority of the host gave a certificate.
  const vouchedPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const isAsked = facts.declared(read('declared')).vouched.has(row.name)
    const canChange = ROUTED.includes(row.made?.kind) && facts.capabilities(read('capabilities')).changes.includes('vouch')
    if (!isAsked && !canChange) return []
    const verb = isAsked ? 'vouchOff' : 'vouchOn'
    const change = canChange ? button(t(verb), () => act.change(row, `vouch ${row.name} ${isAsked ? 'off' : 'on'}`, verb), isAsked ? 'danger' : undefined) : null
    return [panel(t('vouched'), box('p', 'panel-body', element('span', t(isAsked ? 'vouchAsked' : 'vouchNone'), `badge ${isAsked ? 'succeeded' : 'unknown'}`)), change, t('vouchedNote'))]
  }

  const DOMAIN_BADGES = { served: 'succeeded', preparing: 'running', refused: 'cancelled', failed: 'failed' }
  const broughtPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const path = facts.declared(read('declared')).admitted.get(row.name) ?? null
    const canChange = ROUTED.includes(row.made?.kind) && row.made.kind !== 'site' && facts.capabilities(read('capabilities')).changes.includes('welcome')
    if (!path && !canChange) return []
    const told = facts.domains(read('domains'))
    const list = path && told.application === row.name ? told.items : []
    const rows = list.map(({ name, state, at }) => [element('b', name), element('span', t(`brought_${state}`), `badge ${DOMAIN_BADGES[state]}`), when(at)])
    const change = path ? button(t('unwelcome'), () => act.change(row, `unwelcome ${row.name}`, 'unwelcome'), 'danger') : button(t('welcome'), () => act.welcome({ agent: row.agent, name: row.name }))
    const body = path
      ? box('div', null, pairs([[t('broughtCheck'), element('code', `${path}?domain=`)], [t('broughtCount'), told.served === null ? '—' : `${number(told.served)} / ${number(told.most)}`]]), table(t('brought'), ['name', 'state', 'date'], rows, 'noBrought'))
      : nothing('broughtOff')
    return [panel(t('brought'), body, canChange ? change : null, t('broughtNote'))]
  }

  // What a front is given of a backend, without anyone copying a key.
  const borrowedPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const { items, borrowed, unrouted } = facts.declared(read('declared'))
    const canChange = facts.capabilities(read('capabilities')).changes.includes('borrow')
    const own = borrowed.filter((one) => one.name === row.name)
    const takers = borrowed.filter((one) => one.owner === row.name)
    const takes = (item) => !['database', 'group'].includes(item.kind)
    const owners = items.filter((item) => takes(item) && item.kind !== 'site' && item.name !== row.name).map((item) => item.name)
    const canTake = canChange && row.made && takes(row.made) && owners.length
    if (!own.length && !takers.length && !canTake) return []
    const shown = (names) => box('div', null, ...names.map(({ from, to }) => element('code', `${to} = ${from === 'address' ? t('address') : from}`, 'block-text')))
    const end = (one) => (canChange ? button(t('unborrow'), () => act.change({ name: one.name, agent: row.agent }, `unborrow ${one.name} ${one.owner}`, 'unborrow'), 'quiet') : '')
    const rows = [
      ...own.map((one) => [element('b', one.owner), shown(one.names), t('borrowTakes'), end(one)]),
      ...takers.map((one) => [element('b', one.name), shown(one.names), t('borrowGives'), end(one)]),
    ]
    const add = canTake ? button(t('borrow'), () => act.borrow({ agent: row.agent, name: row.name, owners, hidden: owners.filter((one) => unrouted.has(one)) })) : null
    return [panel(t('borrowed'), table(t('borrowed'), ['service', 'name', 'mountSense', 'commands'], rows, 'noBorrow'), add, t('borrowedNote'))]
  }

  // What a container reads of another one, or who reads what it keeps.
  const mountedPanel = (data, row) => {
    if (!facts.isBoxed(row.made?.kind)) return []
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const { items, mounted } = facts.declared(read('declared'))
    const canChange = facts.capabilities(read('capabilities')).changes.includes('mount')
    const own = mounted.filter((one) => one.name === row.name)
    const readers = mounted.filter((one) => one.owner === row.name)
    const owners = items.filter((item) => facts.isBoxed(item.kind) && item.name !== row.name).map((item) => item.name)
    if (!own.length && !readers.length && !(canChange && owners.length)) return []
    const end = (one) => (canChange ? button(t('unmount'), () => act.change({ name: one.name, agent: row.agent }, `unmount ${one.name} ${one.owner}`, 'unmount'), 'quiet') : '')
    const rows = [
      ...own.map((one) => [element('b', one.owner), element('code', one.folder), t('mountReads'), end(one)]),
      ...readers.map((one) => [element('b', one.name), element('code', one.folder), t('mountRead'), end(one)]),
    ]
    const add = canChange && owners.length ? button(t('mount'), () => act.mount({ agent: row.agent, name: row.name, owners })) : null
    return [panel(t('mounted'), table(t('mounted'), ['name', 'mountFolder', 'mountSense', 'commands'], rows, 'noMount'), add, t('mountedNote'))]
  }

  // Folders of another machine, which this container writes too.
  const sharesPanel = (data, row) => {
    if (!facts.isBoxed(row.made?.kind)) return []
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const { shares, changes } = facts.capabilities(read('capabilities'))
    const own = facts.declared(read('declared')).connected.filter((one) => one.name === row.name)
    const canChange = changes.includes('connect')
    const left = shares.filter((share) => !own.some((one) => one.share === share))
    if (!own.length && !(canChange && left.length)) return []
    const end = (one) => (canChange ? button(t('disconnect'), () => act.change(row, `disconnect ${row.name} ${one.share}`, 'disconnect'), 'danger') : '')
    const add = canChange && left.length ? button(t('connectShare'), () => act.connectShare({ agent: row.agent, name: row.name, shares: left })) : null
    return [panel(t('netShares'), table(t('netShares'), ['name', 'mountFolder', 'commands'], own.map((one) => [element('b', one.share), element('code', one.folder), end(one)]), 'noShare'), add, t('sharesNote'))]
  }

  // A database made apart, as its application sees it, or its applications.
  const attachedPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const { items, attached } = facts.declared(read('declared'))
    if (row.kind === 'database') {
      const users = [...attached].filter(([, database]) => database === row.name).map(([name]) => name)
      return [panel(t('attachedTo'), users.length ? pairs(users.map((name) => [name, t('databaseGiven')])) : nothing('attachedToNone'))]
    }
    const given = attached.get(row.name) ?? null
    const canChange = row.made?.kind === 'node' && !row.made.database && facts.capabilities(read('capabilities')).changes.includes('attach')
    if (!canChange && !given) return []
    const databases = items.filter((item) => item.kind === 'database').map((item) => item.name)
    const change = given
      ? button(t('detach'), () => act.change(row, `detach ${row.name}`, 'detach'), 'danger')
      : button(t('attach'), () => act.attach({ agent: row.agent, name: row.name, databases }))
    const state = given ? pairs([[t('database'), given], [t('variable'), element('code', 'DATABASE_URL')]]) : nothing(databases.length ? 'attachNone' : 'attachMissing')
    return [panel(t('attachedDatabase'), state, canChange && (given || databases.length) ? change : null, t('attachNote'))]
  }

  const sleepPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const minutes = facts.declared(read('declared')).sleeping.get(row.name) ?? null
    const canChange = row.made?.kind === 'node' && facts.capabilities(read('capabilities')).changes.includes('sleep')
    if (!canChange && !minutes) return []
    const choose = button(t('configure'), () => act.sleep({ agent: row.agent, name: row.name, minutes }))
    const state = pairs([[t('sleepAfter'), minutes ? lasting(minutes * 60) : t('neverSleeps')]])
    return [panel(t('sleep'), state, canChange ? choose : null, t('sleepNote'))]
  }

  const isUnrouted = (data, row) => facts.declared(data.readings.get(facts.readingKey(row.agent, 'declared'))?.output).unrouted.has(row.name)

  // One that only the applications of the host ask, and its way back to an address.
  const addressTurn = ({ agent, name, isHidden }) =>
    isHidden ? button(t('reroute'), () => act.changeExplained({ name, agent }, 'reroute', `route ${name} usual`)) : button(t('unroute'), () => act.changeExplained({ name, agent }, 'unroute', `unroute ${name}`))

  const unroutedPanel = (data, row) => {
    const isHidden = isUnrouted(data, row)
    const { routes } = facts.declared(data.readings.get(facts.readingKey(row.agent, 'declared'))?.output)
    const canChange = ADDRESSLESS.includes(row.made?.kind) && facts.capabilities(data.readings.get(facts.readingKey(row.agent, 'capabilities'))?.output).changes.includes('unroute')
    if (!isHidden && !canChange) return []
    const state = box('p', 'panel-body', element('span', isHidden ? t('unroutedNow') : routes.get(row.name)?.domain ?? t('defaultAddress'), `badge ${isHidden ? '' : 'succeeded'}`))
    return [panel(t('unrouted'), state, canChange ? addressTurn({ agent: row.agent, name: row.name, isHidden }) : null, t(isHidden ? 'unroutedNote' : 'routedNote'))]
  }

  const answeredPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const { items, answered, routes, unrouted } = facts.declared(read('declared'))
    const canChange = ROUTED.includes(row.made?.kind) && facts.capabilities(read('capabilities')).changes.includes('path')
    const own = answered.filter((one) => one.name === row.name)
    const others = answered.filter((one) => one.to === row.name)
    const isFree = (item) => ROUTED.includes(item.kind) && item.kind !== 'site' && item.name !== row.name && !answered.some((one) => one.name === item.name)
    const targets = others.length || unrouted.has(row.name) ? [] : items.filter(isFree).map((item) => item.name)
    const isPublic = (name) => routes.get(name)?.isPublic ?? false
    const closed = isPublic(row.name) ? targets.filter((name) => !isPublic(name)) : []
    if (!own.length && !others.length && !(canChange && targets.length)) return []
    const end = (one) => (canChange ? button(t('removeVariable'), () => act.change({ name: one.name, agent: row.agent }, `unpath ${one.name} ${one.path}`, 'unpath'), 'danger') : '')
    const rows = [...own, ...others].map((one) => [element('b', one.name), element('code', one.path), element('b', one.to), t(one.isStripped ? 'seesRest' : 'seesWhole'), end(one)])
    const add = canChange && targets.length ? button(t('path'), () => act.path({ agent: row.agent, name: row.name, targets, closed })) : null
    return [panel(t('answeredPaths'), table(t('answeredPaths'), ['name', 'answeredPath', 'answeredBy', 'answeredSees', 'commands'], rows, 'noAnswered'), add, t('answeredNote'))]
  }

  const answersPanel = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const { proxied, headers, moved, cached } = facts.declared(read('declared'))
    const { changes } = facts.capabilities(read('capabilities'))
    const canChange = ROUTED.includes(row.made?.kind) && changes.includes('proxy')
    const canMove = ROUTED.includes(row.made?.kind) && changes.includes('forward')
    const away = moved.filter((one) => one.name === row.name)
    const bounds = proxied.get(row.name) ?? null
    const own = headers.filter((one) => one.name === row.name)
    const kept = cached.filter((one) => one.name === row.name)
    const canHold = ROUTED.includes(row.made?.kind) && row.made.kind !== 'site' && changes.includes('cache')
    if (!canChange && !bounds && !own.length && !away.length && !kept.length) return []
    const target = { agent: row.agent, name: row.name }
    const forget = bounds && canChange ? [button(t('usualBounds'), () => act.change(row, `proxy ${row.name} none`, 'usualBounds'))] : []
    const limits = pairs([[t('bodySize'), bounds ? `${number(bounds.body)} ${t('megabytes')}` : t('usual')], [t('answerDelay'), bounds ? lasting(bounds.seconds) : t('usual')]])
    const rows = own.map(({ header, value }) => [element('b', header), element('code', value), canChange ? box('div', 'actions', button(t('configure'), () => act.header({ ...target, header, value })), button(t('unheader'), () => act.change(row, `unheader ${row.name} ${header}`, 'unheader'), 'danger')) : ''])
    const holds = kept.map(({ path, seconds }) => [element('code', path), held(seconds), canHold ? box('div', 'actions', button(t('configure'), () => act.cachePath({ ...target, path, seconds })), button(t('removeVariable'), () => act.change(row, `uncache ${row.name} ${path}`, 'uncache'), 'danger')) : ''])
    const holding = [button(t('cachePath'), () => act.cachePath(target)), ...(kept.length ? [button(t('purge'), () => act.change(row, `purge ${row.name}`, 'purge'))] : [])]
    const moves = away.map((move) => [element('code', move.from), element('code', move.to), t(move.isPermanent ? 'movedForGood' : 'movedForNow'), canMove ? box('div', 'actions', button(t('configure'), () => act.movePath({ ...target, move })), button(t('removeVariable'), () => act.change(row, `unforward ${row.name} ${move.from}`, 'unforward'), 'danger')) : ''])
    return [
      ...(canMove || away.length ? [panel(t('movedPaths'), table(t('movedPaths'), ['movedFrom', 'movedTo', 'movedFor', 'commands'], moves, 'noMove'), canMove ? button(t('forward'), () => act.movePath(target)) : null, t('movedPathsNote'))] : []),
      ...(canHold || kept.length ? [panel(t('cachedPaths'), table(t('cachedPaths'), ['cachedPath', 'cachedFor', 'commands'], holds, 'noCached'), canHold ? box('div', 'actions', ...holding) : null, t('cachedNote'))] : []),
      panel(t('proxy'), limits, canChange ? box('div', 'actions', button(t('configure'), () => act.proxy({ ...target, bounds })), ...forget) : null, t('proxyNote')),
      panel(t('headers'), table(t('headers'), ['headerName', 'headerValue', ''], rows, 'noHeader'), canChange ? button(t('header'), () => act.header(target)) : null, t('headersNote')),
    ]
  }

  const speedOf = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const isMeasured = facts.declared(read('declared')).measured.has(row.name)
    const canChange = ROUTED.includes(row.made?.kind) && facts.capabilities(read('capabilities')).changes.includes('measure')
    const one = speedsOf(data, row.agent).find(({ name }) => name === row.name)
    if (!isMeasured && !canChange && !one) return []
    const word = isMeasured ? 'measureOff' : 'measureOn'
    const change = canChange ? button(t(word), () => act.change(row, `measure ${row.name} ${isMeasured ? 'off' : 'on'}`, word)) : null
    if (!isMeasured && !one) return [panel(t('speed'), nothing('speedOff'), change, t('speedNote'))]
    const toAdd = one?.visits ? [] : [box('div', null, element('p', t('speedLine'), 'muted'), element('pre', SPEED_LINE, 'terminal'))]
    const most = Math.max(...(one?.days ?? []), 1)
    const [[, mainWord, toldMain]] = SPEEDS
    const isPlotted = Boolean(one?.visits && one.days)
    const graph = isPlotted ? [plotted(t(mainWord), t('perDay'), one.days.map((value) => (value === null ? null : (value / most) * PERCENT)), toldMain(one.main), [toldMain(most), '', '0'], 'week')] : []
    const details = one?.visits ? [pairs([...SPEEDS.map(([kind, title, told]) => [t(title), graded(one, kind, told)]), [t('speedVisits'), number(one.visits)]])] : []
    return [panel(t('speed'), box('div', null, ...toAdd, ...graph, ...details), change, t('speedNote'))]
  }

  const audienceOf = (data, row) => {
    const read = (action) => data.readings.get(facts.readingKey(row.agent, action))?.output
    const isFollowed = facts.declared(read('declared')).audience.has(row.name)
    const canChange = ROUTED.includes(row.made?.kind) && facts.capabilities(read('capabilities')).changes.includes('audience')
    const seen = facts.audience(read(`visits ${row.name}`))
    if (!isFollowed && !canChange && !seen) return []
    const word = isFollowed ? 'audienceOff' : 'audienceOn'
    const change = canChange ? button(t(word), () => act.change(row, `audience ${row.name} ${isFollowed ? 'off' : 'on'}`, word)) : null
    if (!isFollowed && !seen) return [panel(t('audience'), nothing('audienceNone'), change, t('audienceNote'))]
    if (!seen?.total) return [panel(t('audience'), box('div', null, element('p', t('speedLine'), 'muted'), element('pre', VISITS_LINE, 'terminal')), change, t('audienceNote'))]
    const most = Math.max(...seen.days, 1)
    const graph = plotted(t('pageViews'), t('perDay'), seen.days.map((value) => (value / most) * PERCENT), number(seen.total), [number(most), '', '0'], 'week')
    const ranked = (title, list, none) => table(t(title), [title, 'pageViews'], list.map((one) => [element('b', one.name), number(one.count)]), none)
    return [panel(t('audience'), box('div', null, graph, ranked('seenPages', seen.pages, 'noMatch'), ranked('seenFrom', seen.sources, 'noSource')), change, t('audienceNote'))]
  }

  const templatesPanel = () => {
    const found = TEMPLATES.filter((one) => act.matches([one.title, one.image, t(one.use)]))
    if (!found.length) return []
    const cards = found.map((one) => {
      const choose = button(t('configure'), () => act.create('image', one))
      choose.setAttribute('aria-label', `${t('configure')} ${one.title}`)
      const mark = element('span', one.title[0].toUpperCase(), 'initial')
      mark.setAttribute('aria-hidden', 'true')
      const version = one.image.slice(one.image.lastIndexOf(':') + 1)
      return box('article', 'project-card', mark, element('h3', one.title), element('p', t(one.use), 'muted'), box('div', 'project-foot', element('code', version), choose))
    })
    return [panel(t('templates'), box('div', 'panel-body', element('p', t('templatesNote'), 'muted'), box('div', 'card-grid', ...cards)))]
  }

  const cataloguePage = (data) => {
    const models = MODELS.filter((model) => act.matches([t(model.kind), t(model.help)]))
    const cards = models.map((model) => {
      const mark = element('span', model.letter, 'initial')
      mark.setAttribute('aria-hidden', 'true')
      return box('article', 'project-card', mark, element('h3', t(model.kind)), element('p', t(model.help), 'muted'), box('div', 'project-foot', element('span'), button(t('configure'), () => act.create(model.kind))))
    })
    const readers = data.agents.map(({ agent }) => agent).filter((agent) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes.includes('propose'))
    if (readers.length && act.matches([t('recipeOf'), t('recipeCard')])) {
      const mark = element('span', '{}', 'initial')
      mark.setAttribute('aria-hidden', 'true')
      cards.unshift(box('article', 'project-card', mark, element('h3', t('recipeOf')), element('p', t('recipeCard'), 'muted'), box('div', 'project-foot', element('code', 'nidril.json'), button(t('recipeRead'), () => act.createFromRecipe(readers)))))
    }
    return [searchBar(t('search'), cards.length), cards.length ? box('div', 'card-grid', ...cards) : nothing('noMatch'), ...templatesPanel(), bricksPanel(data)]
  }

  const machinesPage = (data) => {
    const sum = (field) => data.agents.reduce((total, agent) => total + (Number(agent.inventory[field]) || 0), 0)
    const cards = data.agents.map((agent) => {
      const memory = memoryUsed(agent.inventory)
      const load = facts.loadPercent(agent.inventory)
      const free = agent.inventory.disk_free_percent
      const disk = free ? PERCENT - Number(free) : null
      const place = agent.place ? [agent.place.organisation, agent.place.project, agent.place.environment].join(' / ') : t('unplaced')
      const gauge = (label, value) => box('div', 'gauge', box('p', null, element('span', label), element('b', percent(value))), meter(value))
      const commands = box('div', 'actions', button(t('ports'), () => act.go('network')), button(t('place'), () => act.place(agent.agent, agent.place)), button(t('revoke'), () => act.revoke(agent.agent), 'danger'))
      const body = box('div', 'panel-body', element('p', place, 'muted'), gauge(`${t('load')} · ${shown(agent.inventory.cpus)} ${t('cores')}`, load), gauge(`${t('memory')} · ${size((Number(agent.inventory.memory_kb) || 0) * KIB)}`, memory), gauge(t('diskUsed'), disk), pairs([[t('kernel'), shown(agent.inventory.kernel)], [t('seen'), when(agent.seen_at)]]), commands)
      return panel(agent.agent, body, badge(agent.online ? 'online' : 'offline'))
    })
    const online = data.agents.filter((agent) => agent.online).length
    return [
      stats(
        stat('server', t('hosts'), String(online), t('hostsNote'), data.agents.length),
        stat('chart', t('cores'), String(sum('cpus')), t('allMachines')),
        stat('data', t('memory'), size(sum('memory_kb') * KIB), t('allMachines')),
        stat('warning', t('offline'), String(data.agents.length - online), t('verify')),
      ),
      cards.length ? box('div', 'split even', ...cards) : nothing(),
    ]
  }

  const CHANGES_SHOWN = 60
  const versions = (text) => element('span', text === null ? '—' : text.replaceAll(',', ', '), 'mono')
  const systemState = (one) => {
    if (one.doing) return box('div', null, element('span', t(`sysDoing_${one.doing}`), 'badge awaiting_approval'), element('small', t('sysDoingNote'), 'muted block-text'))
    const badges = []
    if (one.ready) badges.push(element('span', t('sysEnd_ready'), 'badge awaiting_approval'))
    else if (one.isLatest) badges.push(element('span', t('sysLatest'), 'badge succeeded'))
    else badges.push(element('span', one.newer === null ? t('sysNewerUnknown') : t('sysNewer').replace('{date}', when(one.newer)), 'badge unknown'))
    if (one.mustRestart) badges.push(element('span', t('sysMustRestart'), 'badge awaiting_approval'))
    if (one.ended && one.ended.word !== 'ready') badges.push(element('small', `${t(`sysEnd_${one.ended.word}`)} · ${when(one.ended.at)}`, one.ended.isFailed ? 'badge failed' : 'muted block-text'))
    return box('div', null, ...badges)
  }
  const systemPanels = (data) => {
    const hosts = data.agents.flatMap(({ agent }) => {
      const one = facts.system(data.readings.get(facts.readingKey(agent, 'system'))?.output)
      return one ? [{ agent, one }] : []
    })
    if (!hosts.length) return []
    const rows = hosts.map(({ agent, one }) => {
      const go = one.doing ? [] : [
        ...(one.ready ? [button(t('sysApply'), () => act.applySystem({ agent, ...one }))] : []),
        ...(one.isLatest && !one.ready ? [] : [button(t(one.ready ? 'sysPrepareAgain' : 'sysPrepare'), () => act.prepareSystem({ agent }))]),
        ...(one.mustRestart && one.canRestart ? [button(t('sysRestart'), () => act.restartHost({ agent }), 'danger')] : []),
        ...(one.back === null ? [] : [button(t('sysBack'), () => act.returnSystem({ agent, back: one.back }), 'danger')]),
      ]
      return [element('b', agent), box('div', null, element('span', shown(one.version), 'mono'), element('small', one.dated === null ? '—' : t('sysDated').replace('{date}', when(one.dated)), 'muted block-text')), systemState(one), box('div', 'actions', ...go)]
    })
    const ready = hosts.filter(({ one }) => one.ready).map(({ agent, one }) => {
      const changes = one.changes.slice(0, CHANGES_SHOWN).map((change) => [element('b', change.name), versions(change.from), versions(change.to)])
      const more = one.count > changes.length ? [element('p', t('sysMore').replace('{count}', String(one.count - changes.length)), 'notice calm')] : []
      const kernel = one.ready.mustRestart ? [element('p', t('sysKernel'), 'notice')] : []
      return panel(`${t('sysChanges')} · ${agent}`, box('div', null, ...kernel, table(`${t('sysChanges')} ${agent}`, ['name', 'sysFrom', 'sysTo'], changes, 'sysNoChange'), ...more))
    })
    // Told with more of them by a reading of its own, where there is one.
    const kept = hosts.filter(({ agent }) => !generationsOf(data, agent)).flatMap(({ agent, one }) => one.generations.map((each) => [String(each.number), when(each.at), element('span', shown(each.version), 'mono'), each.isCurrent ? element('span', t('sysCurrent'), 'badge succeeded') : each.isBooted ? element('span', t('sysBooted'), 'badge') : '—', agent]))
    return [panel(t('sysUpdates'), table(t('sysUpdates'), ['agent', 'version', 'state', 'commands'], rows), null, t('sysUpdatesNote')), ...ready, ...(kept.length ? [panel(t('sysGenerations'), table(t('sysGenerations'), ['sysNumber', 'createdAt', 'version', 'state', 'agent'], kept), null, t('sysGenerationsNote'))] : [])]
  }

  const generationsOf = (data, agent) => facts.generations(data.readings.get(facts.readingKey(agent, 'generations'))?.output)
  const generationState = (one) => {
    const said = [[one.isRunning, 'genRuns', 'badge succeeded'], [one.isNext, 'genBoots', 'badge'], [one.isStarted && !one.isRunning, 'sysBooted', 'badge'], [one.isApart, 'genApart', 'badge unknown']].filter(([isTrue]) => isTrue)
    const name = one.name ? [element('span', `${t('genRecovery')} · ${one.name}`, 'badge awaiting_approval')] : []
    return said.length || name.length ? box('div', null, ...said.map(([, word, look]) => element('span', t(word), look)), ...name) : '—'
  }
  const generationPanels = (data) => data.agents.flatMap(({ agent }) => {
    const one = generationsOf(data, agent)
    if (!one || (!one.items.length && !one.drifts.length)) return []
    const canKeep = facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes.includes('generation')
    const commands = (item) => {
      if (!canKeep) return ''
      return item.name ? button(t('genRelease'), () => act.releaseGeneration({ agent, item }), 'danger') : button(t('genKeep'), () => act.keepGeneration({ agent, item }))
    }
    const rows = one.items.map((item) => [String(item.number), when(item.at), element('span', shown(item.version), 'mono'), generationState(item), commands(item)])
    const drifts = one.drifts.map(({ what, since }) => element('p', `${t(`genDrift_${what}`)} ${t('genSince').replace('{date}', when(since))}`, 'notice'))
    return [panel(`${t('sysGenerations')} · ${agent}`, box('div', null, ...drifts, table(`${t('sysGenerations')} ${agent}`, ['sysNumber', 'createdAt', 'version', 'state', 'commands'], rows)), null, t('genNote'))]
  })

  const nixosPage = (data) => {
    const hosts = data.agents.map((agent) => [element('b', agent.agent), shown(agent.inventory.kernel), shown(agent.inventory.arch), shown(agent.inventory.version), badge(agent.online ? 'online' : 'offline')])
    const all = data.agents.flatMap((agent) => {
      const reading = data.readings.get(facts.readingKey(agent.agent, 'declared'))
      if (!reading) return []
      const { items, status } = facts.declared(reading.output)
      return [[element('b', agent.agent), items.map((item) => item.name).join(', ') || '—', shown(status)]]
    })
    return [panel(t('system'), table(t('system'), ['agent', 'kernel', 'architecture', 'version', 'state'], hosts)), ...systemPanels(data), ...generationPanels(data), panel(t('fromConsole'), table(t('fromConsole'), ['agent', 'services', 'lastApply'], all))]
  }

  const PREVIEWED = ['site', 'node', 'dockerfile', 'compose']
  const ROUTED = ['site', 'node', 'dockerfile', 'compose', 'image']
  const DNS_BADGES = { right: 'succeeded', missing: 'unknown', elsewhere: 'unknown', mail: '' }

  const addressesPanel = (data) => {
    const rows = data.agents.flatMap(({ agent }) => {
      const read = (action) => data.readings.get(facts.readingKey(agent, action))?.output
      const { items, routes, unrouted, joined, among, previewed, closed, limits, refused } = facts.declared(read('declared'))
      const { changes } = facts.capabilities(read('capabilities'))
      return items.filter((item) => ROUTED.includes(item.kind)).map((item) => {
        const mayTurn = ADDRESSLESS.includes(item.kind) && changes.includes('unroute')
        const isHidden = unrouted.has(item.name)
        const turn = mayTurn ? addressTurn({ agent, name: item.name, isHidden }) : ''
        if (isHidden) return [element('b', item.name), '—', element('span', t('unroutedNow'), 'badge'), agent, box('div', 'actions', turn)]
        const route = routes.get(item.name) ?? { domain: null, isPublic: false }
        const reach = element('span', t(route.isPublic ? 'reach_public' : 'reach_private'), `badge ${route.isPublic ? 'unknown' : ''}`)
        const edit = changes.includes('route') ? button(t('route'), () => act.route({ agent, name: item.name, kind: item.kind, ...route, mayPublish: changes.includes('public') })) : ''
        const isJoined = joined.has(item.name)
        const groups = among.get(item.name) ?? []
        const ask = changes.includes('join') ? button(t(isJoined ? 'admitted' : 'join'), () => act.join({ agent, name: item.name, isJoined, groups })) : ''
        const leave = isJoined ? button(t('leave'), () => act.change({ name: item.name, agent }, `leave ${item.name}`, 'leave')) : ''
        const access = box('span', null, reach, ...(closed.has(item.name) ? [' ', element('span', t('closed'), 'badge failed')] : []), ...(isJoined ? [' ', element('span', [t('join_signin'), ...groups].join(' · '), 'badge succeeded')] : []), ...(limits.has(item.name) ? [' ', element('span', t('atMost').replace('{count}', limits.get(item.name)), 'badge')] : []), ...(refused.some((one) => one.name === item.name) ? [' ', element('span', t('refusedCount').replace('{count}', refused.filter((one) => one.name === item.name).length), 'badge')] : []))
        const more = changes.includes('redirect') ? button(t('redirect'), () => act.redirect({ agent, name: item.name, address: route.domain ?? t('defaultAddress') })) : ''
        const slow = changes.includes('limit') ? button(t('limit'), () => act.limit({ agent, name: item.name, rate: limits.get(item.name) ?? null })) : ''
        const refuse = changes.includes('refuse') ? button(t('refuse'), () => act.refuse({ agent, name: item.name })) : ''
        const shut = closed.has(item.name) ? button(t('maintainOff'), () => act.change({ name: item.name, agent }, `maintain ${item.name} off`, 'maintainOff')) : changes.includes('maintain') ? button(t('maintain'), () => act.maintain({ agent, name: item.name })) : ''
        const isPreviewed = previewed.has(item.name)
        const branches = PREVIEWED.includes(item.kind) && changes.includes('previews') ? button(t(isPreviewed ? 'previewsOff' : 'previewsOn'), () => act.change({ name: item.name, agent }, `previews ${item.name} ${isPreviewed ? 'off' : 'on'}`, isPreviewed ? 'previewsOff' : 'previewsOn')) : ''
        return [element('b', item.name), route.domain ?? t('defaultAddress'), access, agent, box('div', 'actions', edit, turn, more, ask, leave, slow, refuse, shut, branches)]
      })
    })
    return panel(t('addresses'), table(t('addresses'), ['service', 'address', 'access', 'agent', ''], rows, 'noAddress'), null, t('addressesNote'))
  }

  // What cannot go online as it is says why in place of the button.
  const promotion = ({ agent, name, branch, held }) => {
    if (!held) return ''
    if (held.fitness !== 'ready') return element('small', t(`unfit_${held.fitness}`), 'muted')
    return button(t('promote'), () => act.promote({ agent, name, branch, ...held }))
  }
  const previewsOf = (data) => data.agents.flatMap(({ agent }) => facts.previews(data.readings.get(facts.readingKey(agent, 'previews'))?.output).map((one) => ({ ...one, agent })))
  const previewsPanel = (data, list = previewsOf(data)) => {
    const rows = list.map((one) => [outside(one.branch, one.url), one.name, one.agent, one.held ? element('code', one.held.commit.slice(0, SHORT_REVISION)) : '—', promotion(one)])
    return panel(t('previews'), table(t('previews'), ['branch', 'service', 'agent', 'version', ''], rows, 'noPreview'), null, t('previewsNote'))
  }

  // Nothing is written in a zone unless it is asked here, one address at a time.
  const dnsPanel = (data) => {
    const told = data.agents.map(({ agent }) => ({ agent, can: facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output), ...facts.dns(data.readings.get(facts.readingKey(agent, 'dns'))?.output) }))
    const unread = told.flatMap(({ agent, zones }) => zones.filter((one) => one.state !== 'read').map((one) => element('p', `${one.name} · ${agent} · ${t(`zone_${one.state}`)}`, 'notice')))
    const listed = (values) => (values.length ? box('div', null, ...values.map((value) => element('div', value, 'mono'))) : '—')
    const rows = told.flatMap(({ agent, can, addresses }) => addresses.map((one) => {
      const isOffered = can.changes.includes('point')
      const point = isOffered && ['missing', 'elsewhere'].includes(one.state) ? [button(t('pointHere'), () => act.point({ agent, ...one }))] : []
      const back = isOffered && one.canGoBack ? [button(t('unpoint'), () => act.unpoint({ agent, name: one.name }), 'danger')] : []
      return [box('div', null, element('b', one.name), element('small', agent, 'muted')), element('span', t(`dns_${one.state}`), `badge ${DNS_BADGES[one.state]}`), listed(one.now), listed(one.want), box('div', 'actions', ...point, ...back)]
    }))
    return panel(t('dns'), box('div', null, ...unread, table(t('dns'), ['address', 'state', 'dnsNow', 'dnsWanted', ''], rows, 'noZone')), null, t('dnsNote'))
  }

  const redirectsPanel = (data) => {
    const rows = data.agents.flatMap(({ agent }) => facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output).redirects.map(({ name, address }) => [element('b', address), name, agent, button(t('unredirect'), () => act.change({ name, agent }, `unredirect ${name} ${address}`, 'unredirect'))]))
    return panel(t('redirects'), table(t('redirects'), ['address', 'service', 'agent', ''], rows, 'noRedirect'), null, t('redirectsNote'))
  }

  const refusedPanel = (data) => {
    const rows = data.agents.flatMap(({ agent }) => facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output).refused.map(({ name, address }) => [element('b', address), name, agent, button(t('admit'), () => act.change({ name, agent }, `admit ${name} ${address}`, 'admit'))]))
    return panel(t('refusedVisitors'), table(t('refusedVisitors'), ['address', 'service', 'agent', ''], rows, 'noRefused'), null, t('refusedNote'))
  }

  const certificatesPanel = (data) => {
    const now = Date.now() / 1000
    const list = data.agents.flatMap(({ agent }) => facts.certificates(data.readings.get(facts.readingKey(agent, 'certificates'))?.output, now).map((one) => ({ ...one, agent })))
    const rows = list.map((one) => {
      const isEnding = one.state === 'valid' && one.days < facts.RENEWAL_DAYS
      const state = isEnding ? element('span', t('certificate_ending'), 'badge unknown') : element('span', t(`certificate_${one.state}`), `badge ${CERTIFICATE_BADGES[one.state]}`)
      const name = box('div', null, element('b', one.name), one.isTaken ? element('small', t('certificateTaken'), 'muted block-text') : '')
      return [name, state, one.until === null ? '—' : when(one.until), one.agent]
    })
    const owned = data.agents.map(({ agent }) => ({ agent, given: facts.authority(data.readings.get(facts.readingKey(agent, 'certificates'))?.output) })).filter(({ given }) => given)
    const take = ({ agent, given }) => [element('b', agent), button(t('authorityTake'), () => act.save(`nidril-${agent}.crt`, Uint8Array.from(atob(given), (one) => one.charCodeAt(0))))]
    return box('div', 'stack',
      panel(t('certificates'), table(t('certificates'), ['address', 'state', 'validUntil', 'agent'], rows, 'noCertificate'), null, t('certificatesHelp')),
      ...(owned.length ? [panel(t('ownAuthority'), table(t('ownAuthority'), ['agent', ''], owned.map(take), 'noCertificate'), null, t('ownAuthorityNote'))] : []))
  }

  const firewallPanel = (data) => {
    const named = (port, protocol) => box('span', null, element('b', port), element('small', ` ${protocol.toUpperCase()}`, 'muted'))
    const rows = data.agents.flatMap(({ agent }) => {
      const read = (action) => data.readings.get(facts.readingKey(agent, action))?.output
      const wall = facts.firewall(read('firewall'))
      if (wall.isEnabled === null) return []
      if (!wall.isEnabled) return [['—', element('span', t('firewallOff'), 'badge failed'), '—', agent, '']]
      const { changes } = facts.capabilities(read('capabilities'))
      const listening = facts.openPorts(read('ports')).filter((one) => one.everywhere).map((one) => String(one.port))
      const change = (port, isOpen) => {
        const node = button(t(isOpen ? 'open' : 'close'), () => act.port({ agent, port, isOpen, isListening: listening.includes(port) }), isOpen ? '' : 'danger')
        node.setAttribute('aria-label', `${t(isOpen ? 'openPort' : 'closePort')} ${port}`)
        return node
      }
      const from = (network) => (network ? `${t('through')} ${network}` : t('everywhere'))
      return [
        ...wall.rules.map((rule) => [named(rule.port, rule.protocol), element('span', from(rule.network), `badge ${rule.network ? '' : 'unknown'}`), t(rule.isFromConsole ? 'byConsole' : 'byConfiguration'), agent, rule.isFromConsole ? change(rule.port, false) : '']),
        ...wall.trusted.map((network) => [t('allPorts'), element('span', from(network), 'badge'), t('byConfiguration'), agent, '']),
        ...wall.closed.map((port) => [named(port, 'tcp'), element('span', t('portClosed'), 'badge'), '—', agent, changes.includes('open') ? change(port, true) : '']),
      ]
    })
    return panel(t('firewall'), table(t('firewall'), ['port', 'reach', 'openedBy', 'agent', ''], rows, 'noFirewall'), null, t('firewallHelp'))
  }

  const guardPanel = (data) => {
    const named = (rule) => (RULE_NAMES[rule] ? t(RULE_NAMES[rule]) : rule)
    const rows = data.agents.flatMap(({ agent }) => {
      const { tool, isUp, items } = facts.blocked(data.readings.get(facts.readingKey(agent, 'blocked'))?.output)
      if (tool === null) return []
      if (!isUp) return [['—', element('span', t('guardDown'), 'badge failed'), '—', `${tool} · ${agent}`, '']]
      return items.map((item) => [element('b', item.address), named(item.rule), item.until === null ? '—' : when(item.until), `${tool} · ${agent}`, button(t('unblock'), () => act.change({ name: item.address, agent }, `unblock ${item.address}`, 'unblock'))])
    })
    return panel(t('role_guard'), table(t('role_guard'), ['address', 'reason', 'blockedUntil', 'tool', ''], rows, 'noBlocked'), link(t('bricks'), '#catalogue', 'quiet'), t('guardNote'))
  }

  const devicesPanel = (data) => {
    const hosts = data.agents.flatMap(({ agent }) => {
      const read = (action) => data.readings.get(facts.readingKey(agent, action))?.output
      const one = facts.network(read('devices'))
      return one ? [{ agent, one, can: facts.capabilities(read('capabilities')).changes }] : []
    })
    const rows = hosts.flatMap(({ agent, one, can }) => one.devices.map((device) => [
      element('b', device.name),
      element('code', device.address),
      device.seen === null ? t('deviceNever') : when(device.seen),
      device.received === null ? '—' : `${size(device.received)} / ${size(device.sent)}`,
      agent,
      can.includes('remove') ? button(t('deviceRevoke'), () => act.change({ name: device.name, agent }, `remove ${device.name}`, 'deviceRevoke'), 'danger') : '',
    ]))
    const open = hosts.filter(({ can }) => can.includes('create'))
    const tool = open.length ? button(t('deviceNew'), () => act.newDevice(open.map(({ agent, one }) => ({ agent, ...one })))) : link(t('bricks'), '#catalogue', 'quiet')
    return panel(t('role_network'), table(t('role_network'), ['name', 'address', 'deviceSeen', 'deviceMoved', 'agent', ''], rows, 'noDevice'), tool, t('devicesNote'))
  }

  // A host nobody can call, visited through another one of the fleet.
  const tunnelPanel = (data) => {
    const now = Date.now() / 1000
    const hosts = data.agents.map(({ agent }) => {
      const read = (action) => data.readings.get(facts.readingKey(agent, action))?.output
      return { agent, can: facts.capabilities(read('capabilities')), network: facts.network(read('devices')), line: facts.uplink(read('uplink')), declared: facts.declared(read('declared')) }
    })
    const lines = hosts.filter(({ line }) => line.gateway).map(({ agent, can, line, declared }) => [
      element('b', agent), element('span', t('tunnelLine')), line.gateway,
      element('span', t(facts.isLineUp(line.seen, now) ? 'tunnelUp' : 'tunnelDown'), `badge ${facts.isLineUp(line.seen, now) ? 'succeeded' : 'failed'}`),
      can.changes.includes('remove') && declared.uplink ? button(t('removeVariable'), () => act.change({ name: declared.uplink, agent }, `remove ${declared.uplink}`, 'tunnelCut'), 'danger') : '',
    ])
    const relays = hosts.flatMap(({ agent, can, declared, network }) => declared.relayed.map(({ name, domain, device }) => {
      const seen = network?.devices.find((one) => one.name === device)?.seen ?? null
      return [element('b', domain), element('span', t('tunnelAddress')), `${agent} → ${device}`,
        element('span', t(facts.isLineUp(seen, now) ? 'tunnelUp' : 'tunnelDown'), `badge ${facts.isLineUp(seen, now) ? 'succeeded' : 'failed'}`),
        can.changes.includes('remove') ? button(t('removeVariable'), () => act.change({ name, agent }, `remove ${name}`, 'tunnelWithdraw'), 'danger') : '']
    }))
    const gateways = hosts.filter(({ can, network }) => network && can.changes.includes('create')).map(({ agent, network }) => ({ agent, ...network }))
    const hidden = hosts.filter(({ can, line, network }) => can.hasUplink && can.changes.includes('create') && line.key && !line.gateway && !network).map(({ agent, line }) => ({ agent, key: line.key }))
    const serving = gateways.filter(({ agent, devices }) => devices.length && hosts.find((one) => one.agent === agent).can.changes.includes('public'))
    if (!lines.length && !relays.length && !gateways.length) return []
    const tools = box('div', 'row', gateways.length && hidden.length ? button(t('tunnelLink'), () => act.linkHost(gateways, hidden)) : null, serving.length ? button(t('tunnelPublish'), () => act.publishThrough(serving)) : null)
    return [panel(t('tunnel'), table(t('tunnel'), ['name', 'kind', 'tunnelBy', 'state', ''], [...lines, ...relays], 'tunnelNone'), tools, t('tunnelNote'))]
  }

  // Hosts that call each other directly, and what each lends to the others.
  const meshPanel = (data) => {
    const now = Date.now() / 1000
    const hosts = data.agents.map(({ agent }) => {
      const read = (action) => data.readings.get(facts.readingKey(agent, action))?.output
      const { items, mesh } = facts.declared(read('declared'))
      return { agent, can: facts.capabilities(read('capabilities')), ...facts.mesh(read('mesh')), ...mesh, seen: facts.mesh(read('mesh')).peers, items, isHidden: facts.uplink(read('uplink')).gateway !== null }
    }).filter(({ can, key }) => key && can.changes.includes('reach'))
    if (hosts.length < 2 && !hosts.some(({ address }) => address)) return []
    const pairsOf = hosts.flatMap((host) => host.peers.filter(({ name }) => !(hosts.some((one) => one.agent === name && one.peers.some((peer) => peer.name === host.agent)) && name < host.agent)).map(({ name }) => ({ host, name })))
    const lines = pairsOf.map(({ host, name }) => {
      const isUp = facts.isLineUp(host.seen.get(name) ?? null, now)
      return [element('b', `${host.agent} ↔ ${name}`), t('meshLine'), '', element('span', t(isUp ? 'tunnelUp' : 'tunnelDown'), `badge ${isUp ? 'succeeded' : 'failed'}`), button(t('meshCut'), () => act.partHosts(host.agent, name), 'danger')]
    })
    const uses = hosts.flatMap((host) => host.reached.map((one) => {
      const isServed = hosts.find(({ agent }) => agent === one.host)?.served.some(({ name, hosts: given }) => name === one.service && given.includes(host.agent)) ?? true
      const remains = host.reached.some((other) => other !== one && other.host === one.host && other.service === one.service)
      return [element('b', `${host.agent} · ${one.name}`), t('meshUse'), box('div', '', element('div', `${one.service}.${one.host}.internal:${one.port}`), element('small', one.variable)),
        element('span', t(isServed ? 'meshOpen' : 'meshShut'), `badge ${isServed ? 'succeeded' : 'failed'}`), button(t('meshStop'), () => act.stopUse(host.agent, one, remains), 'quiet')]
    }))
    const serving = hosts.flatMap((host) => host.items.filter(({ kind }) => ['node', 'dockerfile', 'compose', 'image'].includes(kind)).map(({ name }) => ({ agent: host.agent, name, hosts: host.peers.map((peer) => peer.name) })))
    const offers = serving.filter((one) => serving.some((taker) => one.hosts.includes(taker.agent)))
    const tools = box('div', 'actions', hosts.length > 1 ? button(t('meshJoin'), () => act.joinHosts(hosts)) : null, offers.length ? button(t('meshOffer'), () => act.offerService(offers, serving)) : null)
    return [panel(t('mesh'), table(t('mesh'), ['name', 'kind', 'address', 'state', ''], [...lines, ...uses], 'meshNone'), tools, t('meshNote'))]
  }

  // The proxy that was there before, on a host that is being taken over.
  const otherProxyPanel = (data) => {
    const hosts = data.agents.map(({ agent }) => ({ agent, other: facts.otherProxy(data.readings.get(facts.readingKey(agent, 'ports'))?.output) })).filter(({ other }) => other)
    if (!hosts.length) return []
    const rows = hosts.flatMap(({ agent, other }) => [
      ...other.holders.map((one) => [element('b', agent), t('proxyHolds').replace('{proxy}', one.name).replace('{port}', one.port), element('span', t('proxyBlocks'), 'badge failed')]),
      ...(other.former ? [[element('b', agent), t('proxyBeside').replace('{place}', other.former), element('span', t('proxyShares'), 'badge succeeded')]] : []),
    ])
    return [panel(t('otherProxy'), table(t('otherProxy'), ['agent', 'name', 'state'], rows, 'neverMeasured'), null, t('otherProxyNote'))]
  }

  const networkPage = (data) => {
    const ports = data.agents.flatMap((agent) => facts.openPorts(data.readings.get(facts.readingKey(agent.agent, 'ports'))?.output).map((one) => ({ ...one, agent: agent.agent })))
    const tiles = serviceTiles(data.tiles)
    const open = ports.filter((one) => one.everywhere).length
    const portRows = ports.filter((one) => act.matches([one.agent, one.port])).map((one) => [element('b', one.agent), String(one.port), element('span', t(one.everywhere ? 'everyAddress' : 'oneAddress'), `badge ${one.everywhere ? 'unknown' : ''}`)])
    const routes = tiles.map((tile) => [outside(tile.address, tile.url), tile.name, shown(tile.project), new URL(tile.url).protocol === 'https:' ? 'HTTPS' : 'HTTP'])
    return [
      stats(stat('globe', t('address'), String(tiles.length), t('servicesNote')), stat('plug', t('ports'), String(ports.length), t('allMachines')), stat('shield', t('exposedPorts'), String(open), t('firewallNote'))),
      ...otherProxyPanel(data),
      addressesPanel(data),
      dnsPanel(data),
      previewsPanel(data),
      redirectsPanel(data),
      refusedPanel(data),
      signinPanel(data),
      portalPanel(data),
      certificatesPanel(data),
      firewallPanel(data),
      devicesPanel(data),
      ...tunnelPanel(data),
      ...meshPanel(data),
      guardPanel(data),
      panel(t('ports'), table(t('ports'), ['agent', 'port', 'reach'], portRows, 'neverMeasured'), null, t('firewallNote')),
      panel(t('links'), table(t('links'), ['address', 'service', 'project', 'protocol'], routes, 'noServices')),
    ]
  }

  const LENT = { opened: 'running', expired: 'succeeded', recalled: 'succeeded', loaded: 'succeeded' }

  // Opened to a person for a while, or filled from a dump left on the host.
  const lendingPanels = (data, agent) => {
    const read = (action) => data.readings.get(facts.readingKey(agent, action))?.output
    const now = Date.now() / 1000
    const state = facts.databases(read('databases'), now)
    if (!state?.databases.length) return []
    const { changes } = facts.capabilities(read('capabilities'))
    const isBusy = state.load?.state === 'running'
    const rows = state.databases.map((one) => {
      const isFilling = isBusy && state.load.name === one.name
      const badge = isFilling
        ? element('span', t('filling'), 'badge running')
        : one.open
          ? box('span', null, element('span', t(`lent_${one.open.mode}`), 'badge running'), element('small', `${t('untilDate')} ${when(one.open.until)}`, 'muted block-text'))
          : element('span', t('shut'), 'badge')
      const lend = changes.includes('lend') && !isFilling ? [button(t('lend'), () => act.lend({ agent, ...one }))] : []
      const recall = changes.includes('lend') && one.open ? [button(t('recall'), () => act.recall({ agent, name: one.name }), 'danger')] : []
      const load = changes.includes('load') && !isBusy && !one.open && state.dumps.length ? [button(t('fill'), () => act.fill({ agent, name: one.name, dumps: state.dumps }))] : []
      return [element('b', one.name), ENGINES[one.engine] ?? one.engine, badge, box('div', 'actions', ...recall, ...lend, ...load)]
    })
    const last = state.load && !isBusy ? [element('p', `${t(state.load.state === 'done' ? 'filled' : 'notFilled')} ${state.load.name} · ${state.load.file}${state.load.state === 'done' ? '' : ` · ${state.load.said}`}`, state.load.state === 'done' ? 'notice calm' : 'notice')] : []
    const done = state.done.map((one) => [when(one.at), element('b', one.name), element('span', t(`lending_${one.kind}`), `badge ${LENT[one.kind]}`), one.kind === 'loaded' ? one.detail : t(`lent_${one.detail}`)])
    return [
      panel(`${t('lending')} · ${agent}`, box('div', null, ...last, table(`${t('lending')} ${agent}`, ['name', 'kind', 'state', 'commands'], rows, 'noMatch')), null, t(state.dumps.length ? 'lendingNote' : 'lendingNoDump')),
      ...(done.length ? [panel(`${t('lendingDone')} · ${agent}`, table(`${t('lendingDone')} ${agent}`, ['date', 'name', 'state', 'detail'], done, 'noMatch'))] : []),
    ]
  }

  const dataPage = (data) => {
    const rows = data.rows.filter((row) => row.kind === 'database' || row.made?.database || row.made?.cache)
    const engineOf = (row) => (row.kind === 'database' ? facts.declared(data.readings.get(facts.readingKey(row.agent, 'declared'))?.output).items.find((item) => item.name === row.name)?.tool : null) ?? row.made?.engine ?? 'postgresql'
    const kinds = (row) => [row.kind === 'database' || row.made?.database ? ENGINES[engineOf(row)] ?? t('database') : null, row.made?.cache ? t('cache') : null].filter(Boolean).join(' · ')
    return [panel(t('data'), table(t('data'), ['name', 'kind', 'agent', 'project', 'environment'], rows.map((row) => [link(row.name, serviceHref(row, 'data')), kinds(row), row.agent, shown(row.project), shown(row.environment)]), 'noDatabase')), ...data.agents.flatMap(({ agent }) => lendingPanels(data, agent))]
  }

  const variablesOf = (data) =>
    data.agents.flatMap(({ agent, online }) => {
      const state = facts.variables(data.readings.get(facts.readingKey(agent, 'variables')), agent, data.jobs)
      return (state?.applications ?? []).map(({ name, ...one }) => ({ ...one, agent, key: online ? state.key : null, application: name }))
    })

  const OF_PREVIEWS = '@previews'
  const OF_FORGE = '@forge'
  const OF_ALERTS = '@alerts'
  const OF_WEBHOOK = '@webhook'
  const OF_JOURNALS = '@journals'
  const OF_TRACES = '@traces'
  const OF_EVENTS = '@events'
  const OF_ASSISTANT = '@assistant'
  const WEBHOOK_SECRET = 'SECRET'
  const RELAY_NAMES = ['SMTP_HOST', 'SMTP_FROM']
  const FORGE_TOKEN = 'TOKEN'
  const ALERT_ADDRESS = 'URL'
  const isOfAlerts = ({ application }) => application.endsWith(OF_ALERTS)
  const isOfJournals = ({ application }) => application.endsWith(OF_JOURNALS)
  const isOfTraces = ({ application }) => application.endsWith(OF_TRACES)
  const isOfEvents = ({ application }) => application.endsWith(OF_EVENTS)
  const isOfAssistant = ({ application }) => application.endsWith(OF_ASSISTANT)
  const isOfWebhook = ({ application }) => application.endsWith(OF_WEBHOOK)
  const isOfForge = ({ application }) => application.endsWith(OF_FORGE)
  const isOfPreviews = ({ application }) => application.endsWith(OF_PREVIEWS)
  // What the host holds for itself is no group to take.
  const isShared = (one) => one.isGroup && !one.application.includes('@')
  const isRelay = (one) => RELAY_NAMES.every((name) => one.variables.includes(name))
  const isConfigured = (one) => !one.isGroup && !isOfAssistant(one) && !isOfAlerts(one) && !isOfJournals(one) && !isOfTraces(one) && !isOfEvents(one) && !isOfWebhook(one) && !isOfForge(one) && !isOfPreviews(one)
  const ownerOf = (one) => (isOfPreviews(one) ? one.application.slice(0, -OF_PREVIEWS.length) : one.application)

  const END_BADGES = { revoked: 'failed', ended: 'failed', ending: 'awaiting_approval', due: 'awaiting_approval', good: 'succeeded' }
  const END_ORDER = ['revoked', 'ended', 'ending', 'due']
  const endDay = (date) => new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: 'medium', timeZone: 'UTC' }).format(Date.parse(`${date}T00:00:00Z`))
  const endWords = ({ until, every }) => [...(until ? [t('endUntil').replace('{date}', endDay(until))] : []), ...(every ? [t('endEvery').replace('{days}', String(every))] : [])].join(' · ')
  const endBadge = ({ state }) => element('span', t(`end_${state}`), `badge ${END_BADGES[state]}`)
  const replaceOf = ({ agent, key, application, isDated, ends }, name) => button(t('replaceVariable'), () => act.setVariable({ agent, key, application, name, isDated, end: ends[name] }))

  // What no longer lets anything be published, then what soon will not.
  const endsPanel = (list) => {
    const told = list.flatMap((one) => Object.entries(one.ends).filter(([, end]) => end.state !== 'good').map(([name, end]) => ({ one, name, end })))
    if (!told.length) return []
    const rows = told.toSorted((a, b) => END_ORDER.indexOf(a.end.state) - END_ORDER.indexOf(b.end.state)).map(({ one, name, end }) => [element('code', name), one.application, endBadge(end), endWords(end) || '—', one.agent, one.key ? replaceOf(one, name) : ''])
    return [panel(t('variableEnds'), table(t('variableEnds'), ['name', 'service', 'state', 'variableEnd', 'agent', 'commands'], rows, 'noMatch'), null, t('variableEndsNote'))]
  }

  const variablesPanel = (one, title = isOfPreviews(one) ? `${ownerOf(one)} · ${t('previews')}` : one.application, more = []) => {
    const { agent, key, application, variables } = one
    const note = [agent, ...(one.isKept ? [t('inVault')] : []), ...(one.outside && !one.outside.isRead ? [t('storeUnread').replace('{store}', one.outside.store)] : []), ...(isOfPreviews(one) ? [t('previewVariablesNote')] : []), ...(one.built ? [t(`built_${one.built}`)] : [])].join(' · ')
    const add = key ? box('div', 'actions', button(t('importVariables'), () => act.importVariables({ agent, key, application, variables })), button(t('addVariable'), () => act.setVariable({ agent, key, application, isDated: one.isDated })), ...more) : null
    const rows = variables.map((name) => {
      const end = one.ends[name]
      const bounds = one.isDated ? [button(t('variableEnd'), () => act.limitVariable({ agent, application, name, end })), ...(end?.isRevoked ? [] : [button(t('revokeVariable'), () => act.revokeVariable({ agent, application, name }), 'danger')])] : []
      const commands = key ? [replaceOf(one, name), ...bounds, button(t('removeVariable'), () => act.unsetVariable({ agent, application, name }), 'danger')] : []
      const value = end ? box('div', null, endBadge(end), element('small', endWords(end), 'muted block-text')) : element('span', t('hiddenValue'), 'muted')
      return [element('code', name), value, box('div', 'actions', ...commands)]
    })
    const inherited = one.inherited.map(({ name, group }) => [element('code', name), element('span', t('fromGroup').replace('{group}', group), 'muted'), ''])
    const lent = (one.lent ?? []).filter((name) => !variables.includes(name)).map((name) => [element('code', name), element('span', t('fromApplication'), 'muted'), ''])
    const outside = (one.outside?.names ?? []).map((name) => [element('code', name), element('span', t('fromStore').replace('{store}', one.outside.store), 'muted'), ''])
    return panel(title, table(`${t('secrets')} ${application}`, ['name', 'variableValue', 'commands'], [...rows, ...inherited, ...lent, ...outside], 'noVariable'), add, note)
  }

  const canShare = (data, agent) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes.includes('share')

  // Who takes which group, in the order that decides which value prevails.
  const groupsPanel = (data, list) => {
    const hosts = data.agents.map(({ agent }) => agent).filter((agent) => canShare(data, agent))
    if (!hosts.length) return []
    const change = ({ agent, application }, action, verb) => act.change({ name: application, agent }, action, verb)
    const rows = list.filter(isConfigured).filter(({ agent, groups }) => hosts.includes(agent) && (groups.length || list.some((one) => isShared(one) && one.agent === agent))).map((one) => {
      const free = list.filter((other) => isShared(other) && other.agent === one.agent && !one.groups.includes(other.application)).map(({ application }) => application)
      const taken = one.groups.map((group) => button(`${t('untakeGroup')} ${group}`, () => change(one, `unshare ${group} ${one.application}`, 'untakeGroup')))
      const order = one.groups.length ? [...one.groups, one.application].join(' < ') : '—'
      const state = one.isApart ? element('span', t('groupUnread'), 'badge failed') : ''
      return [element('b', one.application), box('div', null, element('code', order), state), one.agent, box('div', 'actions', ...(free.length ? [button(t('takeGroup'), () => act.takeGroup({ agent: one.agent, application: one.application, groups: free }))] : []), ...taken)]
    })
    const add = button(t('newGroup'), () => act.newGroup(hosts))
    return [panel(t('groups'), table(t('groups'), ['service', 'groupOrder', 'agent', 'commands'], rows, 'noGroup'), add, t('groupsNote'))]
  }

  // A group still given is not removed: nothing proposes it.
  const groupPanel = (data, one, list) => {
    const isTaken = list.some(({ agent, groups }) => agent === one.agent && groups.includes(one.application))
    const isRemovable = !isTaken && canShare(data, one.agent)
    const remove = button(t('removeGroup'), () => act.change({ name: one.application, agent: one.agent }, `remove ${one.application}`, 'removeGroup'), 'danger')
    const { changes } = facts.capabilities(data.readings.get(facts.readingKey(one.agent, 'capabilities'))?.output)
    const relay = button(t('mailRelay'), () => act.setRelay(one))
    const attempt = button(t('mailTry'), () => act.tryRelay(one))
    const space = button(t('filesGive'), () => act.giveFiles(one))
    return variablesPanel(one, `${t('group')} · ${one.application}`, [...(changes.includes('files') ? [space] : []), relay, ...(isRelay(one) && changes.includes('mail') ? [attempt] : []), ...(isRemovable ? [remove] : [])])
  }

  // The token is the only thing given here: its name is not asked.
  const forgePanel = (list) => {
    const rows = list.map(({ agent, key, application, variables }) => {
      const isGiven = variables.includes(FORGE_TOKEN)
      const give = button(t(isGiven ? 'replaceVariable' : 'giveToken'), () => act.setVariable({ agent, key, application, name: FORGE_TOKEN }))
      const forget = button(t('removeVariable'), () => act.unsetVariable({ agent, application, name: FORGE_TOKEN }), 'danger')
      const commands = [...(key ? [give] : []), ...(key && isGiven ? [forget] : [])]
      return [element('b', application.slice(0, -OF_FORGE.length)), element('span', t(isGiven ? 'forgeTold' : 'forgeSilent'), `badge ${isGiven ? 'succeeded' : ''}`), agent, box('div', 'actions', ...commands)]
    })
    return panel(t('forgeStatuses'), table(t('forgeStatuses'), ['service', 'state', 'agent', 'commands'], rows, 'noMatch'), null, t('forgeStatusesNote'))
  }

  const secretsPage = (data) => {
    const every = variablesOf(data).filter((one) => !isOfAssistant(one) && !isOfAlerts(one) && !isOfJournals(one) && !isOfTraces(one) && !isOfEvents(one) && !isOfWebhook(one))
    const forges = every.filter((one) => isOfForge(one) && act.matches([one.application, one.agent]))
    const all = every.filter((one) => !isOfForge(one))
    if (!every.length) return [nothing('neverMeasured')]
    const found = all.filter((one) => act.matches([one.application, one.agent, ...one.variables]))
    return [
      stats(stat('key', t('secrets'), String(all.reduce((total, one) => total + one.variables.length, 0)), t('allMachines')), stat('package', t('services'), String(all.filter(isConfigured).length), t('allMachines'))),
      element('p', t('secretsNote'), 'notice calm'),
      ...endsPanel(found),
      ...(found.length || forges.length ? found.map((one) => (one.isGroup ? groupPanel(data, one, every) : variablesPanel(one))) : [nothing('noMatch')]),
      ...groupsPanel(data, every),
      ...(forges.length ? [forgePanel(forges)] : []),
    ]
  }

  const savedOf = (data) => {
    const now = Date.now() / 1000
    return data.agents.map(({ agent }) => ({ agent, state: facts.backups(data.readings.get(facts.readingKey(agent, 'backups'))?.output, now) })).filter((one) => one.state)
  }
  const isProven = ({ state }) => !state.problem && state.trial?.isGood === true

  const hostBackup = (data, { agent, state }) => {
    const command = (unit, label, style) => data.rows.filter((row) => row.agent === agent && row.unit === unit && row.managed).map((row) => button(t(label), () => act.change(row, `start ${unit}`, label), style))
    const health = element('span', t(state.problem ? `backup_${state.problem}` : 'backup_ok'), `badge ${state.problem ? 'failed' : 'succeeded'}`)
    const trial = state.trial ? box('span', null, element('span', t(`trial_${state.trial.end}`), `badge ${state.trial.isGood ? 'succeeded' : 'failed'}`), element('small', ` ${state.trial.at ? when(state.trial.at) : ''}`, 'muted')) : element('span', t('trial_never'), 'badge unknown')
    const details = pairs([
      [t('state'), health],
      [t('lastBackup'), state.last ? when(state.last) : '—'],
      [t('nextBackup'), state.next ? when(state.next) : '—'],
      [t('trial'), trial],
      [t('copies'), `${shown(state.copies)} · ${size(state.size)}`],
      [t('storedAt'), state.isElsewhere ? t('elsewhere') : box('span', null, element('span', t('sameHost'), 'badge unknown'), element('small', ` ${t('sameHostNote')}`, 'muted'))],
      ...(state.isKeyKnown ? [[t('keyAway'), box('span', null, element('span', t(state.keyAt ? 'keyProven' : 'keyUnproven'), `badge ${state.keyAt ? 'succeeded' : 'unknown'}`), element('small', ` ${state.keyAt ? when(state.keyAt) : t('keyAwayNote')}`, 'muted'))]] : []),
      ...(state.missed.length ? [[t('missedGoals'), state.missed.join(', ')]] : []),
    ])
    const commands = box('div', 'actions', ...command(SAVE, 'saveNow', 'primary'), ...command(TRIAL, 'tryRestore', ''))
    return panel(agent, box('div', null, details, box('div', 'panel-body', commands)))
  }

  const restoreState = ({ name, asideSince }, asked) => {
    const isLast = asked?.name === name
    if (isLast && asked.state === 'running') return element('span', t('restoring'), 'badge running')
    const failed = isLast && asked.state === 'failed' ? [element('span', t('restoreFailed'), 'badge failed')] : []
    const aside = asideSince === null ? [] : [element('span', t('restoreDone'), 'badge succeeded'), element('small', when(asideSince), 'muted block-text')]
    return failed.length || aside.length ? box('span', null, ...failed, ...aside) : '—'
  }

  const restorePanel = (data, { agent, state }) => {
    const { changes } = facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output)
    if (!changes.includes('restore') || !state.restorable.length) return []
    const isBusy = state.asked?.state === 'running'
    const rows = state.restorable.map((one) => {
      const choose = one.asideSince === null && state.known.length ? [button(t('restoreIt'), () => act.restoreData({ agent, name: one.name, copies: state.known }))] : []
      const decide = one.asideSince === null ? [] : [button(t('restoreUndo'), () => act.decideRestore({ agent, name: one.name, what: 'undo' })), button(t('restoreKeep'), () => act.decideRestore({ agent, name: one.name, what: 'keep' }), 'danger')]
      return [element('b', one.name), restoreState(one, state.asked), box('div', 'actions', ...(isBusy ? [] : [...choose, ...decide]))]
    })
    return [panel(`${t('restoreOne')} · ${agent}`, table(`${t('restoreOne')} ${agent}`, ['name', 'state', 'commands'], rows, 'noMatch'), null, t('restoreOneNote'))]
  }

  const backupsPage = (data) => {
    const saved = savedOf(data)
    const off = data.agents.map(({ agent }) => ({ agent, output: data.readings.get(facts.readingKey(agent, 'capabilities'))?.output })).filter((one) => one.output && !facts.capabilities(one.output).isSaved).map((one) => one.agent)
    const without = off.length ? [element('p', `${t('backupOff')} ${off.join(', ')}`, 'notice calm')] : []
    if (!saved.length) return without.length ? without : [nothing('neverMeasured')]
    const kept = saved.flatMap(({ agent, state }) => state.kept.map((one) => ({ ...one, agent }))).filter((one) => act.matches([one.name, one.agent, t(`kept_${one.kind}`)]))
    const rows = kept.map((one) => [element('b', one.name), box('div', null, t(`kept_${one.kind}`), element('small', t(`kept_${one.kind}Note`), 'muted block-text')), one.agent])
    return [
      ...without,
      stats(stat('download', t('backups'), String(saved.filter(isProven).length), t('backupsNote'), data.agents.length), stat('warning', t('toFix'), String(saved.filter((one) => one.state.problem).length), t('allMachines')), stat('data', t('keptData'), String(saved.reduce((total, one) => total + one.state.kept.length, 0)), t('allMachines'))),
      ...saved.map((one) => hostBackup(data, one)),
      ...saved.flatMap((one) => restorePanel(data, one)),
      panel(t('keptData'), table(t('keptData'), ['name', 'kind', 'agent'], rows, 'noMatch'), null, t('keptNote')),
      element('p', t('restoreNote'), 'notice calm'),
    ]
  }

  // Where each host tells what is wrong. The address is a secret: only whether
  // one was given is known here.
  const channelTable = (data, isOfIt, give, note, title) => {
    const rows = variablesOf(data).filter(isOfIt).map((one) => {
      const isGiven = one.variables.includes(ALERT_ADDRESS)
      const choose = button(t(isGiven ? 'replaceVariable' : 'giveChannel'), () => give({ ...one, name: ALERT_ADDRESS }))
      const forget = button(t('removeVariable'), () => act.unsetVariable({ agent: one.agent, application: one.application, name: ALERT_ADDRESS }), 'danger')
      const commands = [...(one.key ? [choose] : []), ...(one.key && isGiven ? [forget] : [])]
      return [element('b', one.agent), element('span', t(isGiven ? 'channelGiven' : 'channelMissing'), `badge ${isGiven ? 'succeeded' : ''}`), box('div', 'actions', ...commands)]
    })
    return rows.length ? [panel(t(title), table(t(title), ['agent', 'state', 'commands'], rows, 'noMatch'), null, t(note))] : []
  }
  const relaysOf = (data, agent) => variablesOf(data).filter((one) => one.agent === agent && isShared(one) && isRelay(one)).map(({ application }) => application)
  const channelPanel = (data) => [
    ...channelTable(data, isOfAlerts, (one) => act.setChannel({ ...one, relays: relaysOf(data, one.agent) }), 'alertChannelNote', 'alertChannel'),
    ...channelTable(data, isOfJournals, (one) => act.setDrain(one, 'logDrain'), 'logDrainNote', 'logDrain'),
    ...channelTable(data, isOfTraces, (one) => act.setDrain(one, 'traceDrain'), 'traceDrainNote', 'traceDrain'),
  ]

  const assistantPanel = (data) => channelTable(data, isOfAssistant, act.setAssistant, 'assistantNote', 'assistant')

  const FIRST_MONDAY = Date.UTC(2024, 0, 1)
  const DAY_MS = 86_400_000
  const dayName = (day) => new Intl.DateTimeFormat(document.documentElement.lang, { weekday: 'short', timeZone: 'UTC' }).format(FIRST_MONDAY + ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'].indexOf(day) * DAY_MS)

  const usualPanel = (data) => {
    const hosts = data.agents.map(({ agent }) => agent).filter((agent) => {
      const { changes } = facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output)
      return changes.includes('warn') && changes.includes('silence')
    })
    if (!hosts.length) return []
    const rows = hosts.flatMap((agent) => {
      const { quiet } = facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output)
      return facts.USUAL_ALERTS.map((rule) => {
        const isOff = quiet.includes(rule)
        const verb = isOff ? 'usualOn' : 'usualOff'
        const turn = button(t(verb), () => act.change({ name: t(`usual_${rule}`), agent }, `warn ${rule} ${isOff ? 'on' : 'off'}`, verb), 'quiet')
        return [box('div', null, element('b', t(`usual_${rule}`)), element('small', t(`usual_${rule}Help`), 'muted block-text')), element('span', t(isOff ? 'usualIsOff' : 'usualIsOn'), `badge ${isOff ? 'unknown' : 'succeeded'}`), agent, turn]
      })
    })
    return [panel(t('usualAlerts'), table(t('usualAlerts'), ['name', 'state', 'agent', 'commands'], rows), null, t('usualAlertsNote'))]
  }

  const silencesPanel = (data) => {
    const now = Math.floor(Date.now() / 1000)
    const hosts = data.agents.map(({ agent }) => agent).filter((agent) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes.includes('silence'))
    if (!hosts.length) return []
    const rows = hosts.flatMap((agent) => facts.silences(data.readings.get(facts.readingKey(agent, 'silences'))?.output, now).map((one) => {
      const time = one.end ? `${t('silenceUntil')} ${when(one.end)}` : box('div', null, one.days.map(dayName).join(', '), element('small', `${one.span} · ${one.zone}`, 'muted block-text'))
      const end = button(t('silenceEnd'), () => act.endSilence({ agent, name: one.name }))
      return [element('b', one.name === 'host' ? t('wholeHost') : one.name), time, one.reason, agent, end]
    }))
    const places = hosts.map((agent) => {
      const made = facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output)
      return { agent, names: ['host', ...made.items.map(({ name }) => name), ...made.watched.map(({ name }) => name), ...made.signals] }
    })
    const tools = box('div', 'actions', ...places.flatMap((place) => {
      const label = (word) => (places.length > 1 ? `${t(word)} · ${place.agent}` : t(word))
      return [button(label('silenceOnce'), () => act.silence(place)), button(label('silenceWeekly'), () => act.silenceWeekly(place))]
    }))
    return [panel(t('silences'), table(t('silences'), ['name', 'silenceFor', 'silenceWhy', 'agent', 'commands'], rows, 'noSilence'), tools, t('silencesNote'))]
  }

  // Services of the host that Nidril does not manage: nothing here acts on them.
  const unitsPanel = (data) => {
    const canOf = (agent) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes
    const agents = data.agents.map(({ agent }) => agent)
    const rows = agents.flatMap((agent) =>
      facts.units(data.readings.get(facts.readingKey(agent, 'units'))?.output).map((one) => [
        box('div', null, element('b', one.name), element('small', one.unit, 'muted block-text')),
        element('span', t(one.state), `badge ${UNIT_BADGES[one.state]}`),
        one.since === null ? '—' : when(one.since),
        agent,
        canOf(agent).includes('remove') ? button(t('unitRemove'), () => act.change({ name: one.name, agent }, `remove ${one.name}`, 'unitRemove'), 'quiet') : '',
      ]),
    )
    const hosts = agents.filter((agent) => canOf(agent).includes('mount'))
    if (!rows.length && !hosts.length) return []
    const add = hosts.length ? button(t('unitNew'), () => act.followUnit(hosts)) : null
    return [panel(t('unitsSeen'), table(t('unitsSeen'), ['name', 'state', 'unitSince', 'agent', 'commands'], rows, 'noUnit'), add, t('unitsNote'))]
  }

  // What runs elsewhere and calls when it went well: silence is the problem.
  const signalsPanel = (data) => {
    const now = Date.now() / 1000
    const told = data.agents.map(({ agent }) => ({ agent, ...facts.signals(data.readings.get(facts.readingKey(agent, 'signals'))?.output, now) }))
    const canChange = ({ agent, address }) => address && facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).changes.includes('create')
    const rows = told.flatMap(({ agent, items }) => {
      const made = facts.declared(data.readings.get(facts.readingKey(agent, 'declared'))?.output).signals
      return items.map((one) => {
        const remove = made.includes(one.name) ? button(t('signalRemove'), () => act.change({ name: one.name, agent }, `remove ${one.name}`, 'signalRemove'), 'quiet') : ''
        return [element('b', one.name), element('span', t(one.state), `badge ${SIGNAL_BADGES[one.state]}`), one.last === null ? '—' : when(one.last), when(one.due), agent, remove]
      })
    })
    const hosts = told.filter(canChange)
    if (!rows.length && !hosts.length) return []
    const add = hosts.length ? button(t('signalNew'), () => act.expectSignal(hosts)) : null
    return [panel(t('signals'), table(t('signals'), ['name', 'state', 'signalLast', 'signalDue', 'agent', ''], rows, 'noSignal'), add, t('signalsNote'))]
  }

  const observabilityPage = (data) => {
    const last = data.samples.at(-1) ?? { load: null, memory: null }
    const down = boardOf(data).filter((item) => item.level === 'bad')
    return [
      stats(stat('chart', t('load'), percent(last.load), t('allMachines')), stat('data', t('memory'), percent(last.memory), t('allMachines')), stat('server', t('hosts'), String(data.agents.filter((agent) => agent.online).length), t('hostsNote'), data.agents.length), stat('warning', t('levelBad'), String(down.length), t('board'))),
      ...channelPanel(data),
      ...usualPanel(data),
      ...silencesPanel(data),
      probesPanel(data),
      ...unitsPanel(data),
      ...signalsPanel(data),
      ...statusPagesPanel(data),
      trafficPanel(data),
      speedPanel(data),
      metricsPanel(data),
      loadsPanel(data),
      ...disksPanel(data),
      ...nasPanel(data),
      ...spacePanels(data),
      resources(data),
      everything(data),
    ]
  }

  const whyOf = (item) => [item.decision?.back ? t(`back_${item.decision.back}`) : null, item.isExploited ? t('whyExploited') : null, t({ public: 'whyPublic', private: 'whyPrivate', none: 'whyNone', unknown: 'whyUnknown' }[item.exposure])].filter(Boolean).join(' ')
  const isOfSystem = (item) => item.name === 'host'
  const todoOf = (item, isImage) => {
    const way = isOfSystem(item) ? 'todoSystem' : isImage ? 'todoImage' : 'todoUpdate'
    const key = item.fixed ? way : 'todoNoFix'
    return t(key).replace('{package}', item.package).replace('{version}', item.fixed ?? '')
  }

  const opinionOf = (data, one) => {
    const reading = data.readings.get(facts.readingKey(one.agent, `explanation ${one.name}`))
    if (!reading) return null
    const { model, at, isLocal, sent, answer } = facts.explanation(reading.output)
    const origin = `${model ?? '—'} · ${t(isLocal ? 'modelLocal' : 'modelRemote')} · ${at ? when(at) : '—'}`
    const shownSent = box('details', null, element('summary', t('sentToModel')), element('pre', sent.join('\n'), 'terminal'))
    return box('div', 'panel-body', element('h3', `${one.name} · ${one.agent}`), element('p', origin, 'muted'), ...answer.map((line) => element('p', line)), shownSent)
  }

  const hardeningPanel = (data) => {
    const now = Date.now() / 1000
    const hosts = data.agents.flatMap(({ agent }) => {
      const found = facts.hardening(data.readings.get(facts.readingKey(agent, 'audit'))?.output, now)
      return found ? [{ agent, ...found }] : []
    })
    if (!hosts.length) return []
    const scores = hosts.map((one) => [one.agent, `${t('hostScore').replace('{n}', String(one.score))} · ${when(one.at)}`])
    const rows = hosts.flatMap(({ agent, left }) => left.map((point) => [
      element('span', t(`point_${point.state}`), `badge ${point.state === 'bad' ? 'failed' : 'unknown'}`),
      box('div', null, element('b', t(`point_${point.name}`)), ...(point.detail ? [element('small', point.detail, 'muted block-text')] : [])),
      t(point.state === 'bad' ? `point_${point.name}Todo` : 'pointUnread'),
      agent,
    ]))
    return [panel(t('hostAudit'), box('div', 'prose', pairs(scores), table(t('hostAudit'), ['state', 'point', 'todo', 'agent'], rows, 'noPoint')), null, t('hostAuditNote'))]
  }

  const PASSWORD_BADGES = { none: 'failed', locked: 'succeeded', set: 'awaiting_approval', unknown: 'unknown' }
  const accountsPanel = (data) => {
    const hosts = data.agents.flatMap(({ agent }) => {
      const read = facts.accounts(data.readings.get(facts.readingKey(agent, 'accounts'))?.output)
      return read ? [{ agent, ...read }] : []
    })
    if (!hosts.length) return []
    const people = hosts.flatMap(({ agent, at, accounts }) => accounts.map((one) => [
      box('div', null, element('b', one.name), element('small', one.rights ? t('accountRights').replace('{group}', one.rights) : t('accountPlain'), 'muted block-text')),
      element('span', t(`password_${one.password}`), `badge ${PASSWORD_BADGES[one.password]}`),
      one.hasSsh ? String(one.keys.length) : t('accountNoSsh'),
      when(at),
      agent,
    ]))
    const keys = hosts.flatMap(({ agent, accounts }) => accounts.flatMap((one) => one.keys.map((key) => [
      box('div', null, element('b', key.comment ?? t('keyUnnamed')), element('small', key.print ?? t('keyUnread'), 'muted block-text')),
      one.name,
      box('div', null, element('div', [key.type, key.bits].filter(Boolean).join(' ')), ...(key.isWeak ? [element('span', t('keyWeak'), 'badge failed')] : [])),
      [t(key.isLimited ? 'keyLimited' : 'keyFull'), ...(key.isByHand ? [t('keyByHand')] : [])].join(' · '),
      key.last === null ? t('keyUnused') : when(key.last),
      agent,
    ])))
    return [panel(t('hostAccounts'), box('div', null, table(t('hostAccounts'), ['account', 'accountPassword', 'accountKeys', 'seen', 'agent'], people, 'noAccount'), table(t('accountKeys'), ['accountKey', 'account', 'keyType', 'keyReach', 'keyLast', 'agent'], keys, 'hostNoKey')), null, t('hostAccountsNote'))]
  }

  const SUPPORT_BADGES = { ended: 'failed', ending: 'awaiting_approval', unknown: 'unknown', supported: 'succeeded' }
  const supportPanel = (data) => {
    const now = Date.now() / 1000
    const day = (at) => new Intl.DateTimeFormat(document.documentElement.lang, { dateStyle: 'medium', timeZone: 'UTC' }).format(at * 1000)
    const hosts = data.agents.flatMap(({ agent }) => {
      const read = facts.support(data.readings.get(facts.readingKey(agent, 'support'))?.output, now)
      return read ? [{ agent, ...read }] : []
    })
    if (!hosts.length) return []
    const untilOf = (one) => {
      if (one.until !== null) return day(one.until)
      return one.state === 'supported' ? t('supportUndated') : '—'
    }
    const rows = hosts.flatMap(({ agent, at, items }) => items.map((one) => [
      element('span', t(`support_${one.state}`), `badge ${SUPPORT_BADGES[one.state]}`),
      box('div', null, element('b', one.name ?? t('hostSystem')), element('small', shown(one.version), 'muted block-text')),
      untilOf(one),
      one.holder === 'host' ? t('hostSystem') : one.holder,
      when(at),
      agent,
    ]))
    const told = hosts.flatMap(({ agent, table, isTableOld, unread, left }) => [
      ...(isTableOld && table !== null ? [element('p', `${agent} : ${t('supportOld').replace('{date}', day(table))}`, 'notice')] : []),
      ...(unread.length ? [element('p', `${agent} : ${t('supportUnread').replace('{names}', unread.join(', '))}`, 'notice calm')] : []),
      ...(left > 0 ? [element('p', `${agent} : ${t('sysMore').replace('{count}', String(left))}`, 'notice calm')] : []),
    ])
    return [panel(t('support'), box('div', null, ...told, table(t('support'), ['state', 'supportWhat', 'untilDate', 'service', 'seen', 'agent'], rows, 'noMatch')), null, t('supportNote'))]
  }

  const spacePanels = (data) => {
    const hosts = data.agents.flatMap(({ agent }) => {
      const one = facts.space(data.readings.get(facts.readingKey(agent, 'space'))?.output)
      return one ? [{ agent, one }] : []
    })
    if (!hosts.length) return []
    const taken = hosts.flatMap(({ agent, one }) => one.parts.map((part) => [box('div', null, element('b', t(`part_${part.kind}`)), element('small', part.kind === 'others' ? '' : (part.name ?? ''), 'muted block-text')), size(part.size), when(one.at), agent]))
    const left = hosts.flatMap(({ agent, one }) => one.places.map((place) => `${agent} ${place.name} : ${t('spaceLeft').replace('{left}', size(place.left)).replace('{size}', size(place.size))}`))
    const freed = hosts.flatMap(({ agent, one }) => {
      const scripts = facts.scripts(data.readings.get(facts.readingKey(agent, 'scripts'))?.output)
      return one.freed.map((each) => {
        const item = scripts?.items.find(({ name }) => name === each.script) ?? null
        const go = item && item.since === null ? button(t('runNow'), () => act.runScript({ agent, item })) : element('span', t(item ? 'running' : each.isOffered ? 'unmeasured' : 'spaceNotOffered'), 'muted')
        return [box('div', null, element('b', t(`free_${each.script}`)), element('small', t('spaceOlder').replace('{n}', String(each.days ?? '?')), 'muted block-text')), size(each.size), agent, go]
      })
    })
    const missed = hosts.filter(({ one }) => one.missed.length).map(({ agent, one }) => element('p', `${agent} : ${t('spaceMissed').replace('{parts}', one.missed.map((kind) => t(`part_${kind}`)).join(', '))}`, 'notice'))
    return [
      panel(t('space'), box('div', null, ...missed, element('p', left.join(' · '), 'muted note'), table(t('space'), ['name', 'spaceTaken', 'seen', 'agent'], taken, 'noMatch')), null, t('spaceNote')),
      panel(t('spaceFree'), table(t('spaceFree'), ['name', 'spaceBack', 'agent', 'commands'], freed, 'noMatch'), null, t('spaceFreeNote')),
    ]
  }

  const DISK_BADGES = { bad: 'failed', worn: 'awaiting_approval', unknown: 'unknown', good: 'succeeded' }
  const NAS_PRODUCTS = { truenas: 'TrueNAS', unraid: 'Unraid' }
  const nasPanel = (data) => {
    const now = Date.now() / 1000
    const rows = data.agents.flatMap(({ agent }) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).nas.map((name) => {
      const read = facts.nas(data.readings.get(facts.readingKey(agent, `nas ${name}`))?.output, now)
      if (!read) return [element('span', t('disk_unknown'), 'badge unknown'), element('b', name), '—', '—', '—', agent]
      const hurt = read.parts.filter(({ state }) => state !== 'good').map((one) => `${t(`nas_${one.kind}`)} ${one.name} : ${one.why}`)
      const said = [read.answer === 'here' ? null : t(`nas_${read.answer}`), ...hurt, ...read.alerts.map(({ text }) => text), read.canWrite ? t('nasWrites') : null, read.unread.length ? t('nasUnread') : null].filter(Boolean)
      const held = Object.entries(read.counts).filter(([, count]) => count !== null).map(([kind, count]) => `${t(`nas_${kind}`)} ${count}`)
      return [
        element('span', t(`disk_${read.state}`), `badge ${DISK_BADGES[read.state]}`),
        box('div', null, element('b', name), element('small', NAS_PRODUCTS[read.product] ?? read.product, 'muted block-text')),
        said.length ? box('div', null, ...said.map((line) => element('span', line, 'block-text'))) : '—',
        held.join(' · ') || '—',
        when(read.at),
        agent,
      ]
    }))
    return rows.length ? [panel(t('nasTitle'), table(t('nasTitle'), ['state', 'name', 'diskSigns', 'nasHolds', 'seen', 'agent'], rows, 'noMatch'), null, t('nasNote'))] : []
  }

  const disksPanel = (data) => {
    const now = Date.now() / 1000
    const rows = data.agents.flatMap(({ agent }) => {
      const read = facts.disks(data.readings.get(facts.readingKey(agent, 'disks'))?.output, now)
      return (read?.found ?? []).map((one) => {
        const signs = one.signs.map(({ sign, count }) => t(`disk_${sign}`).replace('{n}', String(count ?? '')))
        const seen = [one.heat === null ? null : `${one.heat} °C`, one.hours === null ? null : t('diskHours').replace('{n}', String(one.hours)), one.used === null ? null : t('disk_used').replace('{n}', String(one.used))].filter(Boolean)
        return [
          element('span', t(`disk_${one.state}`), `badge ${DISK_BADGES[one.state]}`),
          box('div', null, element('b', one.name), element('small', [t(`disk_${one.kind}`), one.model].filter(Boolean).join(' · '), 'muted block-text')),
          signs.join(' · ') || '—',
          seen.join(' · ') || '—',
          when(read.at),
          agent,
        ]
      })
    })
    return rows.length ? [panel(t('disks'), table(t('disks'), ['state', 'diskName', 'diskSigns', 'atReading', 'seen', 'agent'], rows, 'noMatch'), null, t('disksNote'))] : []
  }

  // Asked of every host at once: a flaw in the news is looked for everywhere.
  const componentsPanel = (data) => {
    const hosts = data.agents.filter(({ agent }) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).hasComponents).map(({ agent }) => agent)
    if (!hosts.length) return []
    const action = facts.usesAction(act.query())
    const look = button(t('usesLook'), () => Promise.all(hosts.map((agent) => act.read(agent, action))), 'primary')
    look.disabled = !action
    const told = action ? hosts.flatMap((agent) => { const reading = data.readings.get(facts.readingKey(agent, action)); return reading ? [{ agent, ...facts.components(reading.output) }] : [] }) : []
    const rows = told.flatMap(({ agent, items }) => items.map((one) => [element('b', one.name), element('span', shown(one.version), 'mono'), shown(one.kind), one.application === 'host' ? t('hostSystem') : one.application, agent]))
    const left = told.reduce((sum, { total, items }) => sum + total - items.length, 0)
    const more = left > 0 ? [element('p', t('sysMore').replace('{count}', String(left)), 'notice calm')] : []
    const body = told.length ? box('div', null, table(t('usesTitle'), ['component', 'version', 'usesKind', 'service', 'agent'], rows, 'usesNone'), ...more) : box('div', 'panel-body', nothing(action ? 'usesGo' : 'usesAsk'))
    return [panel(t('usesTitle'), body, look, t('usesNote'))]
  }

  const FLAW_BADGES = { new: 'failed', todo: 'awaiting_approval', progress: 'running', partial: 'awaiting_approval', fixed: 'succeeded', not_applicable: 'cancelled' }
  const canDecide = (data, agent) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).canDecide

  // Left and right move a flaw from its button; the button alone asks for the rest.
  const moveButton = (data, one) => {
    const states = facts.FLAW_STATES.filter((state) => state !== facts.NOT_APPLICABLE || canDecide(data, one.agent) || one.state === state)
    const node = button(t('moveFlaw'), () => act.followFlaw(one, states), 'quiet')
    node.dataset.flaw = `${one.agent} ${one.name} ${one.id}`
    node.setAttribute('aria-label', `${t('moveFlaw')} · ${one.id} · ${one.name} · ${t(`flaw_${one.state}`)}`)
    node.setAttribute('aria-keyshortcuts', 'ArrowLeft ArrowRight')
    node.addEventListener('keydown', (event) => {
      if (!['ArrowLeft', 'ArrowRight'].includes(event.key) || event.altKey || event.ctrlKey || event.metaKey || event.repeat) return
      event.preventDefault()
      const isForward = (event.key === 'ArrowRight') !== (document.documentElement.dir === 'rtl')
      const state = facts.besideFlaw(one.state, isForward ? 1 : -1)
      if (states.includes(state)) act.moveFlaw(one, state)
    })
    return node
  }

  const flawFacts = (one) => {
    const where = one.name === 'host' ? t('hostSystem') : one.name
    const why = one.reason ? `${t(`reason_${one.reason}`)} · ${t('untilDate')} ${when(one.until)}` : one.state === 'fixed' && !one.changedBy ? t('scanGone') : null
    return {
      title: box('div', null, outside(one.id, `https://osv.dev/vulnerability/${encodeURIComponent(one.id)}`), element('small', [`${one.package} ${one.version ?? ''}`.trim(), t(`severity_${one.severity}`)].join(' · '), 'muted block-text')),
      place: box('div', null, element('b', where), element('small', one.agent, 'muted block-text')),
      person: element('span', one.person ?? t('nobodyInCharge'), one.person ? null : 'muted'),
      urgency: facts.isOpenFlaw(one) ? element('span', t(`urgency_${one.urgency}`), `badge ${URGENCY_BADGES[one.urgency]}`) : null,
      why: why ? element('small', why, 'muted block-text') : null,
    }
  }

  const followPanel = (data, [application = '', person = '']) => {
    const names = [...new Set(data.flaws.map((one) => one.application))].sort()
    const people = [...new Set(data.flaws.map((one) => one.person).filter(Boolean))].sort()
    const found = facts.followed(data.flaws, { application, person }).filter((one) => act.matches([one.id, one.package, one.name, one.agent, one.person ?? '']))
    const isList = act.look('flaws') === 'list'
    const go = (name, who) => act.go(`security/${encodeURIComponent(name)}/${encodeURIComponent(who)}`)
    const views = box('div', 'segmented', ...['columns', 'list'].map((view) => {
      const node = button(t(`flaws_${view}`), () => act.prefer('flaws', view))
      node.setAttribute('aria-pressed', String(act.look('flaws') === view))
      return node
    }))
    views.setAttribute('role', 'group')
    views.setAttribute('aria-label', t('followUp'))
    const tools = box('div', 'actions flaw-tools',
      choice(t('service'), [['', t('allApplications')], ...names.map((name) => [name, name === 'host' ? t('hostSystem') : name])], application, (name) => go(name, person)),
      choice(t('inCharge'), [['', t('allPeople')], [facts.NOBODY, t('nobodyInCharge')], ...people.map((name) => [name, name])], person, (who) => go(application, who)),
      views)
    const column = (state) => {
      const ones = found.filter((one) => one.state === state)
      const cards = ones.slice(0, SHOWN_IN_COLUMN).map((one) => {
        const { title, place, person: who, urgency, why } = flawFacts(one)
        return box('li', 'flaw-card', title, place, box('p', null, element('small', `${t('inCharge')} : `, 'muted'), who), why, box('div', 'flaw-foot', urgency, moveButton(data, one)))
      })
      const more = ones.length > cards.length ? element('p', t('sysMore').replace('{count}', String(ones.length - cards.length)), 'muted note') : null
      return box('section', 'flaw-column', box('h3', null, element('span', t(`flaw_${state}`)), element('small', String(ones.length), 'muted')), cards.length ? box('ul', null, ...cards) : null, more)
    }
    const rows = () => found.slice(0, SHOWN_WEAKNESSES).map((one) => {
      const { title, place, person: who, urgency, why } = flawFacts(one)
      return [box('div', null, element('span', t(`flaw_${one.state}`), `badge ${FLAW_BADGES[one.state]}`), why), title, place, urgency ?? '—', who, moveButton(data, one)]
    })
    const list = () => box('div', 'prose', table(t('followUp'), ['state', 'flaw', 'service', 'urgency', 'inCharge', ''], rows()))
    const content = () => (isList ? list() : box('div', 'flaw-board', ...facts.FLAW_STATES.map(column)))
    const body = found.length ? content() : nothing(data.flaws.length ? 'noMatch' : 'noFollowUp')
    return [panel(t('followUp'), body, data.flaws.length ? tools : null, t('followUpNote'))]
  }

  const securityPage = (data, params = []) => {
    const { reports, items, aside } = facts.weaknesses(data.agents, data.readings)
    const mayDecide = (agent) => facts.capabilities(data.readings.get(facts.readingKey(agent, 'capabilities'))?.output).canDecide
    const scanners = data.rows.filter((row) => row.unit === SCAN && row.managed)
    const scan = scanners.map((row) => button(scanners.length > 1 ? `${t('scanNow')} · ${row.agent}` : t('scanNow'), () => act.change(row, `start ${SCAN}`, 'scanNow'), 'primary'))
    if (!reports.length) return [...hardeningPanel(data), ...supportPanel(data), ...accountsPanel(data), element('p', t(scanners.length ? 'neverScanned' : 'scanOff'), 'notice calm'), box('div', 'actions', ...scan), ...(data.flaws.length ? followPanel(data, params) : []), ...assistantPanel(data)]
    const isImage = (item) => data.rows.some((row) => row.agent === item.agent && row.name === item.name && row.kind === 'image')
    const many = (level) => String(items.filter((item) => item.urgency === level).length)
    const matching = items.filter((item) => act.matches([item.id, item.package, item.name, item.agent]))
    const rowsOf = (found) => found.slice(0, SHOWN_WEAKNESSES).map((item) => [
      element('span', t(`urgency_${item.urgency}`), `badge ${URGENCY_BADGES[item.urgency]}`),
      box('div', null, outside(item.id, `https://osv.dev/vulnerability/${encodeURIComponent(item.id)}`), element('small', `${[item.package, item.version].filter(Boolean).join(' ')} · ${t(`severity_${item.severity}`)}${item.score ? ` ${item.score}` : ''}`, 'muted block-text')),
      box('div', null, element('b', isOfSystem(item) ? t('hostSystem') : item.name), element('small', item.agent, 'muted block-text')),
      whyOf(item),
      box('div', null, element('p', todoOf(item, isImage(item))), ...(mayDecide(item.agent) ? [button(t('decide'), () => act.decide(item), 'quiet')] : [])),
    ])
    // Cut by a search or by its length, a list does not prove that nothing is left.
    const emptyOf = (key) => {
      if (matching.length !== items.length) return 'noMatch'
      return reports.every((one) => one.isWhole) ? key : 'flawsCut'
    }
    const flaws = (title, found, none, note) => panel(t(title), box('div', 'prose', table(t(title), ['urgency', 'flaw', 'service', 'why', 'todo'], rowsOf(found), none)), null, t(note))
    const put = aside.map((one) => [
      outside(one.id, `https://osv.dev/vulnerability/${encodeURIComponent(one.id)}`),
      box('div', null, element('b', one.name), element('small', one.agent, 'muted block-text')),
      box('div', null, element('span', t(`kind_${one.kind}`), 'badge'), element('small', t(`reason_${one.reason}`), 'muted block-text')),
      when(one.until),
      button(t('reopenFlaw'), () => act.reopen(one), 'quiet'),
    ])
    const seen = reports.map((one) => [`${one.name} · ${one.agent}`, `${t(`reach_${one.exposure}`)} · ${count('knownFlaws', one.total)}${one.fixable === null ? '' : ` · ${count('fixableFlaws', one.fixable)}`} · ${one.scanned ? when(one.scanned) : '—'} · ${t('database_date')} ${one.database ?? '—'}`])
    const opinions = reports.map((one) => opinionOf(data, one)).filter(Boolean)
    return [
      stats(stat('warning', t('urgency_now'), many('now'), t('urgencyNowNote')), stat('bell', t('urgency_soon'), many('soon'), t('urgencySoonNote')), stat('shield', t('exploited'), String(items.filter((item) => item.isExploited).length), t('whyExploited'))),
      ...hardeningPanel(data),
      ...supportPanel(data),
      ...accountsPanel(data),
      ...(reports.some((one) => one.hidesExploited) ? [element('p', t('hidesExploited'), 'notice')] : []),
      searchBar(t('search'), matching.length, ...scan),
      ...followPanel(data, params),
      ...componentsPanel(data),
      flaws('flawsToTreat', matching.filter(facts.isActionable), emptyOf(items.length ? 'noFlawToTreat' : 'noFlaw'), 'flawsToTreatNote'),
      flaws('flawsWaiting', matching.filter((item) => !facts.isActionable(item)), emptyOf('noFlawWaiting'), 'flawsWaitingNote'),
      ...(data.agents.some(({ agent }) => mayDecide(agent)) ? [panel(t('aside'), box('div', 'prose', table(t('aside'), ['flaw', 'service', 'decision', 'untilDate', ''], put, 'noAside')), null, t('asideNote'))] : []),
      ...assistantPanel(data),
      panel(t('opinion'), box('div', null, ...(opinions.length ? opinions : [nothing('opinionOff')])), null, t('opinionNote')),
      panel(t('scanned'), pairs(seen), null, t('scannedNote')),
    ]
  }

  const keptPanel = (data, row) => {
    const can = facts.capabilities(data.readings.get(facts.readingKey(row.agent, 'capabilities'))?.output)
    if (!can.canFind) return []
    const action = facts.searchAction(row.unit, act.query())
    const reading = action ? data.readings.get(facts.readingKey(row.agent, action)) : null
    const shown = () => {
      if (!action) return nothing('keptWords')
      if (!reading) return nothing('keptAsk')
      if (!reading.output) return nothing('keptNone')
      const log = element('pre', reading.output, 'terminal')
      log.tabIndex = 0
      return log
    }
    const look = button(t('findKept'), () => act.read(row.agent, action), 'primary')
    look.disabled = !action
    return [panel(t('keptLogs'), box('div', 'panel-body', shown()), look, t('keptLogsNote'))]
  }

  // What each host offers to run, when it runs by itself, and how it ended.
  const automationPage = (data) => {
    const hosts = data.agents.flatMap(({ agent }) => {
      const one = facts.scripts(data.readings.get(facts.readingKey(agent, 'scripts'))?.output)
      return one ? [{ agent, one }] : []
    })
    if (!hosts.length) return [panel(t('automation'), nothing('scriptsNone'), null, t('scriptsNote'))]
    const offered = hosts.flatMap(({ agent, one }) => one.items.map((item) => ({ agent, item, last: one.runs.find((run) => run.name === item.name) ?? null })))
    const all = offered.filter(({ agent, item }) => act.matches([item.name, item.text, agent]))
    const pace = (item) => {
      if (item.after) return t('scriptAfter').replace('{name}', item.after)
      if (!item.schedule) return t('scriptByHand')
      return box('div', null, element('span', item.schedule, 'mono'), item.isSuspended ? element('span', t('suspendedTask'), 'badge') : element('small', item.next === null ? '—' : t('scriptNext').replace('{date}', when(item.next)), 'muted block-text'))
    }
    const state = (item, last) => {
      if (item.since !== null) return box('div', null, element('span', t('running'), 'badge running'), element('small', when(item.since), 'muted block-text'))
      return last ? box('div', null, element('span', t(last.end), `badge ${last.end === 'scriptLate' ? 'failed' : last.end}`), element('small', when(last.at), 'muted block-text')) : t('neverRun')
    }
    const rows = all.map(({ agent, item, last }) => {
      const unit = `${facts.SCRIPT_UNIT}${item.name}`
      const go = item.since === null ? button(t('runNow'), () => act.runScript({ agent, item })) : button(t('scriptStop'), () => act.stopScript({ agent, item }), 'danger')
      const turn = item.schedule ? [button(t(item.isSuspended ? 'resumeTask' : 'suspendTask'), () => act.turnScript({ agent, item }))] : []
      return [box('div', null, element('b', item.name), element('small', item.text ?? '', 'muted block-text')), pace(item), state(item, last), agent, box('div', 'actions', go, button(t('logs'), () => act.read(agent, `logs ${unit}`)), ...turn)]
    })
    const ran = hosts.flatMap(({ agent, one }) => one.runs.map((run) => ({ agent, ...run }))).sort((a, b) => b.at - a.at)
    const history = ran.map((run) => [element('b', run.name), element('span', t(run.end), `badge ${run.end === 'scriptLate' ? 'failed' : run.end}`), run.from ? t('scriptAfter').replace('{name}', run.from) : t(`script_${run.why}`), run.values.length ? element('span', run.values.join(' '), 'mono') : '—', lasting(run.seconds), when(run.at), run.agent])
    const read = all.flatMap(({ agent, item }) => {
      const reading = data.readings.get(facts.readingKey(agent, `logs ${facts.SCRIPT_UNIT}${item.name}`))
      if (!reading) return []
      const log = element('pre', reading.output || t('noOutput'), 'terminal')
      log.tabIndex = 0
      return [panel(`${t('logs')} · ${item.name} · ${agent}`, box('div', 'panel-body', log))]
    })
    const left = hosts.reduce((sum, { one }) => sum + one.total - one.items.length, 0)
    const more = left > 0 ? [element('p', t('sysMore').replace('{count}', String(left)), 'notice calm')] : []
    return [
      searchBar(t('search'), all.length),
      panel(t('scriptsTitle'), box('div', null, table(t('scriptsTitle'), ['name', 'scriptWhen', 'state', 'agent', 'commands'], rows, 'scriptsNoMatch'), ...more), null, t('scriptsNote')),
      ...read,
      panel(t('scriptsRuns'), table(t('scriptsRuns'), ['name', 'state', 'scriptWhy', 'scriptValues', 'duration', 'date', 'agent'], history, 'scriptsNoRun'), null, t('scriptsRunsNote')),
    ]
  }

  const logsPage = (data, [agent, name]) => {
    const readable = data.rows.filter((row) => row.readable)
    if (!readable.length) return [nothing('neverMeasured')]
    const row = readable.find((one) => one.agent === agent && one.name === name) ?? readable[0]
    const reading = data.readings.get(facts.readingKey(row.agent, `logs ${row.unit}`))
    const options = readable.map((one) => [`${one.agent}/${one.name}`, `${one.name} · ${one.agent}`])
    const lines = (reading?.output ?? '').split('\n').filter((line) => line && act.matches([line])).length
    const filter = choice(t('service'), options, `${row.agent}/${row.name}`, (value) => act.go(`logs/${value}`))
    const save = reading?.output ? [button(t('download'), () => act.save(`${row.name}.log`, reading.output))] : []
    return [searchBar(t('search'), lines, filter, button(t('read'), () => act.read(row.agent, `logs ${row.unit}`), 'primary'), ...save), box('section', 'panel', journal(reading?.output), element('p', t('logsMasked'), 'muted note')), ...keptPanel(data, row)]
  }

  // Lines between the moments that were measured; a gap stays a gap.
  const plotOf = ({ points, least, most }) => {
    const low = Math.min(least, 0)
    const height = most - low || 1
    const runs = [[]]
    points.forEach((value, index) => {
      if (value === null) runs.push([])
      else runs.at(-1).push(`${((index * GRAPH_WIDTH) / (points.length - 1)).toFixed(1)},${(GRAPH_HEIGHT - ((value - low) / height) * GRAPH_HEIGHT).toFixed(1)}`)
    })
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
    svg.setAttribute('viewBox', `0 0 ${GRAPH_WIDTH} ${GRAPH_HEIGHT}`)
    svg.setAttribute('preserveAspectRatio', 'none')
    svg.classList.add('curve-plot')
    svg.append(...runs.filter((run) => run.length).map((run) => {
      const line = document.createElementNS('http://www.w3.org/2000/svg', 'polyline')
      line.setAttribute('points', (run.length === 1 ? [run[0], run[0]] : run).join(' '))
      return line
    }))
    return svg
  }
  const boardPanel = (data, board, one, index) => {
    const place = facts.placeOf(one, data.rows, data.agents)
    const reading = place && data.readings.get(facts.readingKey(place.agent, facts.questionOf(one, place)))
    const what = one.kind === 'host' ? t({ cpu: 'load', memory: 'memory', disk: 'disk_disk' }[one.measure]) : one.kind === 'journal' ? t('logs') : one.measure
    const covers = one.hours ? ` · ${t(`last_${one.hours}`)}` : ''
    const head = box('div', 'series-head', box('div', null, element('h3', one.title), element('p', `${one.application ? `${one.application} · ` : ''}${what}${covers} · ${place?.agent ?? one.host}`, 'muted')))
    const drawn = one.kind === 'journal' ? null : facts.drawing(reading?.output)
    const shown = (value) => (one.kind === 'host' ? percent(value) : number(value))
    let content = element('p', t(place ? 'panelUnread' : 'panelAbsent'), 'muted')
    if (one.kind === 'journal' && reading) content = journal(reading.output)
    if (drawn && drawn.most === null) content = element('p', t('panelEmpty'), 'muted')
    else if (drawn) {
      const plot = plotOf(drawn)
      plot.setAttribute('role', 'img')
      plot.setAttribute('aria-label', `${one.title} · ${t('panelLeast')} ${shown(drawn.least)} · ${t('panelMost')} ${shown(drawn.most)}`)
      const axis = box('div', 'axis', element('span', shown(drawn.most)), element('span', shown(Math.min(drawn.least, 0))))
      axis.setAttribute('aria-hidden', 'true')
      head.append(element('p', drawn.last === null ? '—' : shown(drawn.last), 'number'))
      content = box('div', null, box('div', 'plot wide', axis, plot), element('p', `${when(drawn.from)} – ${when(drawn.from + drawn.step * (drawn.points.length - 1))}`, 'muted span'))
    }
    const first = button(t('panelEarlier'), () => act.movePanel(board, index))
    first.disabled = index === 0
    return box('article', 'panel series', head, content, box('div', 'actions', first, button(t('removeVariable'), () => act.removePanel(board, index), 'danger')))
  }
  const boardsPage = (data, [name]) => {
    const create = [button(t('boardNew'), act.newBoard, 'primary'), button(t('boardImport'), act.importBoard)]
    const board = data.boards.find((one) => one.name === name) ?? data.boards[0]
    if (!board) return [panel(t('boards'), nothing('noBoards'), ...create)]
    const chosen = choice(t('boards'), data.boards.map((one) => [one.name, one.name]), board.name, (value) => act.go(`boards/${value}`))
    const places = board.panels.flatMap((one) => {
      const place = facts.placeOf(one, data.rows, data.agents)
      return place ? [{ agent: place.agent, action: facts.questionOf(one, place) }] : []
    })
    const read = button(t(act.isMeasuring() ? 'measuring' : 'boardRead'), () => act.readBoard(places), 'primary')
    read.disabled = act.isMeasuring() || !places.length
    const add = button(t('panelNew'), () => act.newPanel(board, data))
    add.disabled = board.panels.length >= facts.MOST_PANELS
    const tools = box('div', 'actions', read, add, button(t('boardExport'), () => act.save(`${board.name}.json`, `${JSON.stringify(board, null, 2)}\n`)), button(t('boardImport'), act.importBoard), button(t('boardNew'), act.newBoard), button(t('boardRemove'), () => act.removeBoard(board), 'danger'))
    const grid = board.panels.length ? box('div', 'board-grid', ...board.panels.map((one, index) => boardPanel(data, board, one, index))) : panel(board.name, nothing('noPanels'))
    return [box('section', 'panel board-bar', chosen, tools), grid]
  }

  const RECEIVER_BADGES = { good: 'succeeded', silent: 'failed', unusable: 'failed', new: '' }
  const DELIVERY_BADGES = { sent: 'succeeded', waiting: 'running', failed: 'failed' }

  // What a host sends outside, and what it reads there, gathered from each subject.
  const integrationsPage = (data) => {
    const hosts = data.agents.flatMap(({ agent }) => {
      const one = facts.events(data.readings.get(facts.readingKey(agent, 'events'))?.output)
      return one ? [{ agent, one }] : []
    })
    const receivers = hosts.flatMap(({ agent, one }) => one.receivers.map((each) => [
      box('div', null, element('b', each.name === 'console' ? t('eventFromConsole') : each.name), element('small', each.kinds.length ? each.kinds.map((kind) => t(`event_${kind.replace('.', '_')}`)).join(' · ') : t('eventAll'), 'muted block-text')),
      box('div', null, element('span', t(`receiver_${each.state}`), `badge ${RECEIVER_BADGES[each.state]}`), each.waiting ? element('small', t('eventWaiting').replace('{count}', String(each.waiting)), 'muted block-text') : ''),
      each.state === 'unusable' ? '—' : t(each.isSigned ? 'eventSigned' : 'eventUnsigned'),
      each.last === null ? '—' : when(each.last),
      agent,
    ]))
    const sent = hosts.flatMap(({ agent, one }) => one.sent.map((each) => ({ agent, ...each }))).sort((a, b) => b.at - a.at)
    const found = sent.filter((each) => act.matches([each.subject, each.receiver, each.agent, t(`event_${each.kind}`)]))
    const rows = found.map((each) => [
      element('b', t(`event_${each.kind}`)),
      each.subject,
      each.receiver === 'console' ? t('eventFromConsole') : each.receiver,
      box('div', null, element('span', t(`delivery_${each.state}`), `badge ${DELIVERY_BADGES[each.state]}`), element('small', [each.code ?? t('eventNoAnswer'), t('eventTries').replace('{count}', String(each.attempts))].join(' · '), 'muted block-text')),
      when(each.at),
      each.state === 'waiting' ? '' : button(t('eventResend'), () => act.resend({ agent: each.agent, id: each.id })),
    ])
    const given = (isOfIt, name, page) => variablesOf(data).filter(isOfIt).map((one) => [element('b', t(name)), one.agent, element('span', t(one.variables.includes(ALERT_ADDRESS) ? 'channelGiven' : 'channelMissing'), `badge ${one.variables.includes(ALERT_ADDRESS) ? 'succeeded' : ''}`), link(t('integrationSee'), page)])
    const zones = data.agents.flatMap(({ agent }) => facts.dns(data.readings.get(facts.readingKey(agent, 'dns'))?.output).zones.map((zone) => [element('b', `DNS · ${zone.name}`), agent, zone.provider, link(t('integrationSee'), '#network')]))
    const forges = variablesOf(data).filter(isOfForge).map((one) => [element('b', `${t('integrationForge')} · ${one.application.slice(0, -OF_FORGE.length)}`), one.agent, element('span', t(one.variables.includes(FORGE_TOKEN) ? 'channelGiven' : 'channelMissing'), `badge ${one.variables.includes(FORGE_TOKEN) ? 'succeeded' : ''}`), link(t('integrationSee'), '#secrets')])
    const others = [...given(isOfAlerts, 'alertChannel', '#observability'), ...given(isOfJournals, 'logDrain', '#observability'), ...given(isOfTraces, 'traceDrain', '#observability'), ...given(isOfAssistant, 'assistant', '#security'), ...zones, ...forges]
    return [
      ...channelTable(data, isOfEvents, act.setReceiver, 'eventReceiverNote', 'eventReceiver'),
      panel(t('eventReceivers'), table(t('eventReceivers'), ['destination', 'state', 'eventSignature', 'eventLast', 'agent'], receivers, 'eventNobody'), null, t('eventReceiversNote')),
      searchBar(t('search'), found.length),
      panel(t('eventSent'), table(t('eventSent'), ['event', 'subject', 'destination', 'state', 'date', ''], rows, 'eventNothing'), null, t('eventSentNote')),
      panel(t('integrationOthers'), table(t('integrationOthers'), ['service', 'agent', 'state', ''], others, 'noMatch'), null, t('integrationOthersNote')),
    ]
  }

  const mcpPage = () => {
    const tools = pairs(MCP_TOOLS.map((tool) => [element('code', tool), element('span', t('readOnly'), 'badge online')]))
    const command = element('pre', 'nidril-fleet mcp <operator-dir> <controller-address> [act]', 'terminal')
    return [element('p', t('mcpNote'), 'notice calm'), element('p', t('mcpAct'), 'muted'), box('div', 'split even', panel(t('tools'), tools), panel(t('commandLine'), command))]
  }

  const settingsPage = (data) => {
    const choices = (name, values) =>
      box('div', 'choices', ...values.map((value) => {
        const node = button(act.lookLabel(name, value), () => act.prefer(name, value))
        node.setAttribute('aria-pressed', String(act.look(name) === value))
        return node
      }))
    const language = choice(t('language'), act.languages(), act.language(), act.speak)
    const appearance = box('div', 'panel-body', ...['theme', 'palette', 'type'].flatMap((name) => [element('h3', t({ theme: 'mode', palette: 'color', type: 'font' }[name])), choices(name, act.looks(name))]))
    const health = data.health
    const controller = pairs([[t('version'), health.version], [t('state'), badge(health.status === 'ok' ? 'online' : 'verify')], [t('online'), String(health.agents.online)], [t('offline'), String(health.agents.offline)]])
    return [box('div', 'split even', box('div', 'stack', panel(t('language'), box('div', 'panel-body', language)), panel(t('appearance'), appearance)), box('div', 'stack', panel(t('controller'), controller), panel(t('rights'), pairs([[t('principal'), data.principal]]), link(t('rights'), '#rights', 'quiet'))))]
  }

  return {
    home: overview,
    projects: projectsPage,
    services: servicesPage,
    service: servicePage,
    deployments: deploymentsPage,
    catalogue: cataloguePage,
    machines: machinesPage,
    nixos: nixosPage,
    network: networkPage,
    data: dataPage,
    backupsPage,
    secrets: secretsPage,
    observability: observabilityPage,
    boards: boardsPage,
    security: securityPage,
    logs: logsPage,
    automation: automationPage,
    mcp: mcpPage,
    integrations: integrationsPage,
    settings: settingsPage,
    measureButton,
  }
}
