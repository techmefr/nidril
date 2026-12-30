import { memoryUsed, projects, serviceTiles, usage } from './views.mjs'

const STEPS = 10

export function overview(data, { t, element, badge, soon }) {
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

  const card = (project) => {
    const box = element('article', null, 'card')
    const head = element('h3', project.name ?? t('otherServices'))
    const initial = element('span', (project.name ?? t('otherServices')).slice(0, 1).toUpperCase(), 'initial')
    initial.setAttribute('aria-hidden', 'true')
    head.prepend(initial)
    const list = element('ul')
    list.append(
      ...project.services.map((service) => {
        const link = element('a', service.name)
        link.href = service.url
        link.target = '_blank'
        link.rel = 'noreferrer noopener'
        const item = element('li')
        item.append(link, element('small', service.address, 'muted'))
        return item
      }),
    )
    box.append(head, list, element('p', t('serviceCount').replace('{n}', String(project.services.length)), 'muted'))
    return box
  }

  const heading = (title, ...extra) => {
    const head = element('div', null, 'heading')
    head.append(element('h2', title), ...extra)
    return head
  }

  const list = projects(tiles)
  const cards = element('div', null, 'cards')
  cards.append(...list.map(card))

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

  const rows = releases
    ? releases.slice(0, 4).map((r) => [r.application, t(r.kind === 'deploy' ? 'publication' : 'rollback'), r.state])
    : jobs.slice(0, 4).map((j) => [j.action.split(' ').slice(0, 2).join(' '), j.agent, j.state])
  const recent = element('section', null, 'widget')
  const all = element('a', t('seeAll'))
  all.href = releases ? '#deployments' : '#jobs'
  const items = element('ul')
  items.append(
    ...rows.map(([name, detail, state]) => {
      const item = element('li')
      const text = element('div')
      text.append(element('b', name), element('small', detail, 'muted'))
      item.append(text, badge(state))
      return item
    }),
  )
  recent.append(heading(t(releases ? 'recentDeployments' : 'latestJobs'), all), rows.length ? items : element('p', t('empty'), 'muted'))

  const below = element('div', null, 'below')
  below.append(resources, recent)

  const newProject = element('button', t('newProject'))
  newProject.type = 'button'
  newProject.disabled = true
  newProject.append(soon())

  return [
    figures,
    heading(t('projects'), newProject),
    list.length ? cards : element('p', t('noServices'), 'muted'),
    below,
  ]
}
