import { board, memoryUsed, serviceTiles, usage } from './views.mjs'

const STEPS = 10

export function overview(data, { t, element, when, soon, create }) {
  const { agents, jobs, services, releases } = data
  const tiles = serviceTiles(services)
  const online = agents.filter((agent) => agent.online).length
  const active = jobs.filter((job) => job.state === 'queued' || job.state === 'running').length

  const figure = (icon, title, value, note) => {
    const box = element('div', null, 'figure')
    const mark = element('i', null, `icon ${icon}`)
    mark.setAttribute('aria-hidden', 'true')
    const text = element('div')
    text.append(element('p', title, 'muted'), value, element('p', note, 'muted'))
    box.append(mark, text)
    return box
  }
  const number = (value, total) => {
    const strong = element('p', String(value), 'number')
    if (total !== undefined) strong.append(element('small', ` / ${total}`))
    return strong
  }

  const figures = element('div', null, 'figures')
  figures.append(
    figure('cube', t('services'), number(tiles.length), t('servicesNote')),
    figure('server', t('hosts'), number(online, agents.length), t('hostsNote')),
    figure('task', t('activeJobs'), number(active), t('activeJobsNote')),
    figure('shield', t('backups'), soon(), t('backupsNote')),
  )

  const heading = (title, ...extra) => {
    const head = element('div', null, 'heading')
    head.append(element('h2', title), ...extra)
    return head
  }

  const meter = (label, percent) => {
    const column = element('li')
    const bar = element('span', null, 'led')
    bar.setAttribute('aria-hidden', 'true')
    const lit = percent === null ? 0 : Math.round((percent / 100) * STEPS)
    for (let step = 0; step < STEPS; step += 1) bar.append(element('i', null, step < lit ? 'on' : ''))
    column.append(bar, element('b', percent === null ? '—' : `${percent} %`), element('small', label, 'muted'))
    return column
  }
  const graph = (title, note, average, values) => {
    const box = element('div', null, 'graph')
    const head = element('div', null, 'heading')
    const text = element('div')
    text.append(element('h3', title), element('p', note, 'muted'))
    head.append(text, element('p', average, 'number'))
    const columns = element('ul')
    columns.append(...values.map(([label, percent]) => meter(label, percent)))
    box.append(head, columns)
    return box
  }

  const { memory, disk } = usage(agents)
  const percent = (value) => (value === null ? '—' : `${value} %`)
  const resources = element('section', null, 'widget')
  const graphs = element('div', null, 'graphs')
  graphs.append(
    graph(t('memory'), t('memoryNote'), percent(memory), agents.map((a) => [a.agent, memoryUsed(a.inventory)])),
    graph(
      t('diskUsed'),
      t('diskNote'),
      percent(disk),
      agents.map((a) => [a.agent, a.inventory.disk_free_percent ? 100 - Number(a.inventory.disk_free_percent) : null]),
    ),
  )
  const history = element('p', t('history'), 'muted')
  history.append(soon())
  resources.append(heading(t('resources')), agents.length ? graphs : element('p', t('empty'), 'muted'), history)

  const LEVELS = { bad: ['failed', 'levelBad'], warn: ['unknown', 'levelWarn'], ok: ['succeeded', 'levelOk'], unknown: ['', 'levelUnknown'] }
  const row = (item) => {
    const tr = element('tr')
    const name = element('th')
    name.scope = 'row'
    if (item.url) {
      const link = element('a', item.name)
      link.href = item.url
      link.target = '_blank'
      link.rel = 'noreferrer noopener'
      name.append(link)
    } else name.append(element('b', item.name))
    if (item.detail) name.append(element('small', ` ${item.detail}`, 'muted'))
    const [style, word] = LEVELS[item.level]
    const state = element('td')
    state.append(element('span', t(word), `badge ${style}`))
    tr.append(
      name,
      element('td', t(item.kind)),
      state,
      element('td', t(item.event)),
      element('td', item.version || '—'),
      element('td', item.since ? when(item.since) : '—'),
    )
    return tr
  }
  const rows = board({ agents, jobs, releases, tiles })
  const head = element('tr')
  head.append(...['name', 'kind', 'state', 'happening', 'version', 'since'].map((word) => {
    const th = element('th', t(word))
    th.scope = 'col'
    return th
  }))
  const thead = element('thead')
  thead.append(head)
  const tbody = element('tbody')
  tbody.append(...rows.map(row))
  const table = element('table')
  table.append(element('caption', t('board'), 'visually-hidden'), thead, tbody)
  const scroll = element('div', null, 'scroll board')
  scroll.tabIndex = 0
  scroll.append(table)
  const status = element('section', null, 'panel')
  status.append(rows.length ? scroll : element('p', t('empty'), 'muted'))

  return [figures, heading(t('board'), ...(create ? [create] : [])), status, resources]
}
