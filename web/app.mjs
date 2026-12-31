import { client, takeToken } from './api.mjs'
import { demo } from './demo.mjs'
import { messages, RIGHT_TO_LEFT } from './i18n.mjs'
import { deployments } from './model.mjs'
import { overview } from './overview.mjs'
import { found, opens, step } from './palette.mjs'
import * as views from './views.mjs'

const $ = (id) => document.getElementById(id)
const sample = new URLSearchParams(location.search).has('demo')
const token = takeToken(location, history, sessionStorage)
const call = sample ? demo : token ? client(token, fetch.bind(window)) : null
const REFRESH = 10000

const preferred = navigator.language.slice(0, 2)
let language = localStorage.getItem('language') ?? (preferred in messages ? preferred : 'en')
let page = 'home'
let data = null
let problem = ''
let principal = ''
let environment = ''

// The first of each list is what a new visitor gets.
const LOOKS = {
  theme: ['dark', 'light', 'auto'],
  palette: ['pulse', 'iris', 'carbon', 'orchid', 'dracula'],
  type: ['asap', 'space', 'manrope', 'plex'],
}

function look(name, wanted = localStorage.getItem(name)) {
  const value = LOOKS[name].includes(wanted) ? wanted : LOOKS[name][0]
  if (value === 'auto') delete document.documentElement.dataset[name]
  else document.documentElement.dataset[name] = value
  for (const choice of document.querySelectorAll(`button[data-${name}]`))
    choice.setAttribute('aria-pressed', String(choice.dataset[name] === value))
  return value
}

const prefer = (name, value) => localStorage.setItem(name, look(name, value))

function toggleTheme() {
  const dark = document.documentElement.dataset.theme ?? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')
  prefer('theme', dark === 'dark' ? 'light' : 'dark')
}

const t = (key) => messages[language][key] ?? key

function element(tag, text, className) {
  const node = document.createElement(tag)
  if (text !== undefined && text !== null) node.textContent = text
  if (className) node.className = className
  return node
}

function button(label, onClick, className) {
  const node = element('button', label, className)
  node.type = 'button'
  node.addEventListener('click', onClick)
  return node
}

const when = (at) =>
  new Intl.DateTimeFormat(language, { dateStyle: 'short', timeStyle: 'short' }).format(at * 1000)

const badge = (state) => element('span', t(state), `badge ${state}`)

function cell(...children) {
  const td = element('td')
  td.append(...children)
  return td
}

// One dialog serves every form and confirmation.
function ask(title, ok, fields = [], text = '') {
  const dialog = $('dialog')
  $('dialog-title').textContent = title
  $('dialog-text').textContent = text
  $('dialog-ok').textContent = ok
  $('dialog-ok').hidden = !ok
  const inputs = fields.map((field) => {
    const label = element('label', t(field.name))
    const input = element(field.options ? 'select' : 'input')
    input.name = field.name
    if (field.options) {
      for (const value of field.options) {
        const option = element('option', t(value))
        option.value = value
        input.append(option)
      }
    } else {
      input.type = field.type ?? 'text'
      input.required = !field.optional
      input.autocomplete = 'off'
    }
    if (field.value !== undefined) input.value = field.value
    label.append(input)
    return label
  })
  $('fields').replaceChildren(...inputs)
  dialog.returnValue = ''
  dialog.showModal()
  return new Promise((resolve) => {
    const finish = (values) => {
      $('form').onsubmit = null
      dialog.onclose = null
      if (dialog.open) dialog.close()
      resolve(values)
    }
    $('form').onsubmit = (event) => {
      event.preventDefault()
      const values = {}
      for (const input of $('fields').querySelectorAll('input, select')) {
        values[input.name] = input.type === 'file' ? input.files[0] : input.value.trim()
      }
      finish(values)
    }
    dialog.onclose = () => finish(null)
  })
}

async function change(name, body) {
  try {
    const answer = await call(name, body)
    await load()
    return answer
  } catch (error) {
    await ask(t('refused'), '', [], explain(error))
    return null
  }
}

function explain(error) {
  return t(`error${error.status}`) === `error${error.status}` ? t('error') : t(`error${error.status}`)
}

function download(name, bytes) {
  const link = element('a')
  link.href = URL.createObjectURL(new Blob([bytes], { type: 'application/octet-stream' }))
  link.download = name
  link.click()
  URL.revokeObjectURL(link.href)
}

const PLACE = ['organisation', 'project', 'environment']

async function place(agent, current) {
  const fields = [{ name: 'agent', value: agent }, ...PLACE.map((name) => ({ name, value: current?.[name] }))]
  const values = await ask(t('place'), t('place'), fields, t('placeHelp'))
  if (values) await change('place', values)
}

async function enrol() {
  const fields = [{ name: 'agent' }, { name: 'request', type: 'file' }, { name: 'days', type: 'number', value: 90 }]
  const values = await ask(t('enrol'), t('enrol'), fields, t('enrolHelp'))
  if (!values) return
  const request = views.toHex(new Uint8Array(await values.request.arrayBuffer()))
  const issued = await change('enrol', { agent: values.agent, request, days: Number(values.days) })
  if (!issued) return
  download('agent.crt', views.fromHex(issued.certificate))
  download('ca.crt', views.fromHex(issued.authority))
}

async function revoke(agent) {
  if (await ask(t('revoke'), t('revoke'), [], `${agent} — ${t('revokeHelp')}`)) await change('revoke', { agent })
}

async function submit() {
  const key = crypto.randomUUID()
  const fields = [
    { name: 'agent' },
    { name: 'kind', options: views.KINDS },
    { name: 'application', optional: true },
    { name: 'revision', optional: true },
  ]
  const values = await ask(t('newJob'), t('send'), fields, t('newJobHelp'))
  if (values) await change('submit', { agent: values.agent, key, action: views.actionText(values) })
}

async function createApp() {
  const key = crypto.randomUUID()
  const agents = await call('agents')
  const fields = [
    { name: 'agent', value: agents[0]?.agent },
    { name: 'kind', options: views.CREATIONS },
    { name: 'name' },
    { name: 'source', optional: true },
    { name: 'branch', value: 'main', optional: true },
    { name: 'database', options: ['no', 'yes'] },
    { name: 'cache', options: ['no', 'yes'] },
  ]
  const values = await ask(t('create'), t('create'), fields, t('createHelp'))
  if (values) await change('submit', { agent: values.agent, key, action: views.creationText(values) })
}

// The one button that creates, with its picture and its key.
function createButton() {
  const node = button('', createApp, 'primary create')
  const mark = element('i', null, 'icon plus')
  mark.setAttribute('aria-hidden', 'true')
  const key = element('kbd', 'C')
  key.setAttribute('aria-hidden', 'true')
  node.append(mark, element('b', t('create')), key)
  node.setAttribute('aria-keyshortcuts', 'C')
  return node
}

async function jobCommand(command, job) {
  const text = `#${job.id} ${job.agent} — ${job.action}`
  if (!(await ask(t(command), t(command), [], `${text}. ${t(`${command}Help`)}`))) return
  if (command === 'cancel') await change('cancel', { id: job.id })
  // The digest is read just before: it covers what was shown, or approval fails.
  else if (command === 'approve') await approve(job.id)
  else await change('reconcile', { id: job.id, applied: command === 'applied' })
}

async function approve(id) {
  try {
    const { digest } = await call('job', { id })
    await change('approve', { id, digest })
  } catch (error) {
    await ask(t('refused'), '', [], explain(error))
  }
}

async function detail(id) {
  try {
    const job = await call('job', { id })
    await ask(`#${job.id} — ${t(job.state)}`, '', [], job.output ?? t('noOutput'))
  } catch (error) {
    await ask(t('refused'), '', [], explain(error))
  }
}

async function addRule() {
  const fields = [
    { name: 'principal' },
    { name: 'effect', options: ['allow', 'deny'] },
    { name: 'verb', options: views.VERBS },
    { name: 'organisation' },
    ...['project', 'environment', 'host', 'resource'].map((name) => ({ name, optional: true })),
  ]
  const values = await ask(t('addRule'), t('addRule'), fields, t('scopeHelp'))
  if (values) await change('grant', views.ruleBody(values))
}

async function removeRule(rule) {
  const text = `${rule.principal} : ${t(rule.effect)} ${t(rule.verb)} — ${views.scopeText(rule)}`
  if (await ask(t('removeRule'), t('removeRule'), [], text)) await change('ungrant', views.ruleBody(rule))
}

const soon = () => element('em', t('soon'), 'soon')

function environments(agents) {
  const names = [...new Set(agents.map((agent) => agent.place?.environment).filter(Boolean))].sort()
  if (!names.includes(environment)) environment = ''
  $('environment').replaceChildren(
    ...['', ...names].map((name) => {
      const option = element('option', name || t('allEnvironments'))
      option.value = name
      return option
    }),
  )
  $('environment').value = environment
  $('environment').parentElement.hidden = !names.length
}

function renderHome() {
  if (data === null) {
    $('home').replaceChildren(element('p', problem ? '' : t('loading'), 'muted'))
    return
  }
  environments(data.agents)
  const agents = data.agents.filter((agent) => !environment || agent.place?.environment === environment)
  const names = new Set(agents.map((agent) => agent.agent))
  const jobs = environment ? data.jobs.filter((job) => names.has(job.agent)) : data.jobs
  $('home').replaceChildren(...overview({ ...data, agents, jobs }, { t, element, when, soon, create: call && !sample ? createButton() : null }))
}

// Acknowledged alerts, kept in this browser.
const seen = () => JSON.parse(localStorage.getItem('acknowledged') ?? '[]')
let known = []

function acknowledge(ids) {
  localStorage.setItem('acknowledged', JSON.stringify([...seen(), ...ids].slice(-500)))
  load()
}

function ring(count) {
  $('pending').textContent = String(count)
  $('pending').hidden = !count
}

async function attention() {
  const [agents, jobs] = await Promise.all([call('agents'), call('jobs')])
  known = agents
  const list = views.alerts(agents, jobs, seen())
  ring(list.length)
  return list
}

// The menu names a subject; its tabs are the pages. A name ending in "*" is
// announced and not built yet.
const GROUPS = {
  infrastructure: ['machines', 'data*'],
  operations: ['alerts', 'jobs', 'audit', 'observability*'],
  administration: ['rights', 'settings*'],
}

const groupOf = (name) => Object.keys(GROUPS).find((group) => GROUPS[group].includes(name))

// Tabs are links: the address says where one is, and "back" works.
function tabs() {
  const group = groupOf(page)
  $('tabs').hidden = !group
  $('tabs').setAttribute('aria-label', group ? t(group) : '')
  $('tabs').replaceChildren(
    ...(GROUPS[group] ?? []).map((name) => {
      if (name.endsWith('*')) {
        const off = element('span', t(name.slice(0, -1)), 'off')
        off.append(soon())
        return off
      }
      const link = element('a', t(name))
      link.href = `#${name}`
      if (name === page) link.setAttribute('aria-current', 'page')
      return link
    }),
  )
  for (const link of document.querySelectorAll('[data-group]')) {
    if (link.dataset.group === group) link.setAttribute('aria-current', 'page')
    else link.removeAttribute('aria-current')
  }
  document.title = `${t(page)} · Nidril`
}

const PAGES = {
  home: {},
  alerts: {
    columns: ['level', 'event', 'resource', 'commands'],
    toolbar: () => [button(t('acknowledgeAll'), () => acknowledge((data ?? []).map((alert) => alert.id)), 'primary')],
    texts: (a) => [t(a.event), a.resource, t(a.level)],
    stats: () => [],
    row: (alert) => [
      cell(badge(alert.level)),
      element('th', t(alert.event)),
      element('td', alert.resource),
      cell(...(alert.job ? [button(t('detail'), () => detail(alert.job))] : []), button(t('acknowledge'), () => acknowledge([alert.id]))),
    ],
  },
  machines: {
    call: 'agents',
    columns: ['agent', 'state', 'placement', 'load', 'memory', 'disk', 'seen', 'commands'],
    toolbar: () => [button(t('place'), () => place()), button(t('enrol'), enrol, 'primary')],
    texts: (m) => [m.agent, m.place?.project, m.place?.environment, m.inventory.arch],
    stats: (list) => [
      [t('machines'), list.length],
      [t('online'), list.filter((m) => m.online).length],
      [t('offline'), list.filter((m) => !m.online).length],
    ],
    row: (m) => {
      const name = element('th')
      name.scope = 'row'
      name.append(element('b', m.agent), element('code', `${m.inventory.os ?? ''} ${m.inventory.arch ?? ''}`))
      const used = views.memoryUsed(m.inventory)
      const commands = cell(button(t('place'), () => place(m.agent, m.place)), button(t('revoke'), () => revoke(m.agent), 'danger'))
      return [
        name,
        cell(badge(m.online ? 'online' : 'offline')),
        element('td', m.place ? PLACE.map((part) => m.place[part]).join(' / ') : t('unplaced')),
        element('td', m.inventory.load ?? '—'),
        element('td', used === null ? '—' : `${used} %`),
        element('td', m.inventory.disk_free_percent ? `${m.inventory.disk_free_percent} %` : '—'),
        element('td', when(m.seen_at)),
        commands,
      ]
    },
  },
  jobs: {
    call: 'jobs',
    columns: ['number', 'agent', 'action', 'state', 'commands'],
    toolbar: () => [button(t('newJob'), submit, 'primary')],
    texts: (j) => [j.id, j.agent, j.action, t(j.state)],
    stats: (list) => [
      [t('queued'), list.filter((j) => j.state === 'queued').length],
      [t('running'), list.filter((j) => j.state === 'running').length],
      [t('unknown'), list.filter((j) => j.state === 'unknown').length],
    ],
    row: (job) => {
      const number = element('th')
      number.scope = 'row'
      number.append(element('code', `#${job.id}`))
      const commands = views.jobCommands(job.state).map((command) => button(t(command), () => jobCommand(command, job)))
      return [
        number,
        element('td', job.agent),
        cell(element('code', job.action)),
        cell(badge(job.state), job.attempts ? element('span', ` ${t('attempts')} ${job.attempts + 1}`, 'muted') : ''),
        cell(button(t('detail'), () => detail(job.id)), ...commands),
      ]
    },
  },
  rights: {
    call: 'rules',
    columns: ['principal', 'effect', 'verb', 'scope', 'commands'],
    toolbar: () => [button(t('addRule'), addRule, 'primary')],
    texts: (r) => [r.principal, r.verb, views.scopeText(r)],
    stats: () => [],
    row: (rule) => [
      element('td', rule.principal),
      cell(badge(rule.effect)),
      element('td', t(rule.verb)),
      cell(element('code', views.scopeText(rule))),
      cell(button(t('removeRule'), () => removeRule(rule), 'danger')),
    ],
  },
  audit: {
    call: 'audit',
    columns: ['date', 'principal', 'action', 'target', 'reference', 'decision'],
    toolbar: () => [],
    texts: (d) => [d.actor, d.verb, d.target, d.resource, d.reference],
    stats: () => [],
    row: (d) => [
      element('td', when(d.at)),
      element('td', d.actor),
      element('td', d.verb),
      element('td', [d.target, d.resource].filter(Boolean).join(' / ')),
      cell(element('code', d.reference)),
      cell(badge(d.allowed ? 'allowed' : 'denied')),
    ],
  },
  deployments: {
    columns: ['application', 'kind', 'state', 'duration', 'date'],
    toolbar: () => [],
    texts: (d) => [d.application, d.revision, t(d.state)],
    stats: () => [],
    row: (item) => {
      const name = element('th')
      name.scope = 'row'
      name.append(element('b', item.application), element('code', item.revision.slice(0, 7)))
      if (item.live) name.append(element('em', t('live')))
      const seconds = item.duration === null ? '—' : `${item.duration} s`
      return [name, element('td', t(item.kind === 'deploy' ? 'publication' : 'rollback')), cell(badge(item.state)), element('td', seconds), element('td', when(item.at))]
    },
  },
}

function translate() {
  document.documentElement.lang = language
  document.documentElement.dir = RIGHT_TO_LEFT.includes(language) ? 'rtl' : 'ltr'
  for (const choice of document.querySelectorAll('[data-language]'))
    choice.setAttribute('aria-pressed', String(choice.dataset.language === language))
  for (const node of document.querySelectorAll('[data-i18n]')) node.textContent = t(node.dataset.i18n)
  for (const node of document.querySelectorAll('[data-i18n-label]'))
    node.setAttribute('aria-label', t(node.dataset.i18nLabel))
  $('search').placeholder = t('shortcut')
  $('palette-query').placeholder = t('command')
}

function render() {
  translate()
  for (const link of document.querySelectorAll('[data-page]')) {
    if (link.dataset.page === page) link.setAttribute('aria-current', 'page')
    else link.removeAttribute('aria-current')
  }
  tabs()
  $('title').textContent = t(groupOf(page) ?? page)
  $('crumb').textContent = t(page)
  $('deploy').hidden = page !== 'home'
  if (page === 'alerts') environments(known)
  $('environment').parentElement.hidden = !['home', 'alerts'].includes(page) || $('environment').options.length < 2
  $('subtitle').textContent = t(`${page}Help`)
  $('who').textContent = principal
  $('notice').textContent = sample ? t('sample') : ''
  $('notice').hidden = !sample
  $('home').hidden = page !== 'home'
  $('table').hidden = page === 'home'
  $('stats').hidden = page === 'home'
  if (page === 'home') {
    $('notice').textContent = problem || $('notice').textContent
    $('notice').hidden = !problem && !sample
    renderHome()
    return
  }
  const view = PAGES[page]
  const all = (data ?? []).filter((item) => page !== 'alerts' || !environment || item.environment === environment)
  const shown = all.filter((item) => views.matches(view.texts(item), $('search').value))
  $('caption').textContent = t(page)
  $('actions').replaceChildren(
    ...(page === 'deployments' || !call ? [] : [...view.toolbar(), button(t('refresh'), load)]),
  )
  $('stats').replaceChildren(
    ...view.stats(all).map(([label, value]) => {
      const box = element('div')
      box.append(element('dt', label), element('dd', String(value)))
      return box
    }),
  )
  $('head').replaceChildren(
    ...view.columns.map((column) => {
      const th = element('th', t(column))
      th.scope = 'col'
      return th
    }),
  )
  $('rows').replaceChildren(
    ...shown.map((item) => {
      const tr = element('tr')
      tr.append(...view.row(item))
      return tr
    }),
  )
  $('count').textContent = t('count').replace('{n}', String(shown.length))
  let message = problem
  if (!message && data === null) message = t('loading')
  else if (!message && !all.length) message = t(page === 'alerts' ? 'noAlerts' : page === 'deployments' && call && !sample ? 'noHistory' : 'empty')
  else if (!message && !shown.length) message = t('noMatch')
  $('message').textContent = message
}

async function read(wanted) {
  if (wanted === 'deployments') {
    // The controller does not collect deployment histories yet.
    if (call && !sample) return []
    const answer = await fetch(sample ? 'sample.json' : 'report.json', { cache: 'no-store' })
    if (!answer.ok) throw Object.assign(new Error(), { status: answer.status })
    return deployments(await answer.json())
  }
  if (!call) throw Object.assign(new Error(), { status: 401 })
  if (!principal) principal = (await call('me')).principal
  if (wanted === 'alerts') return attention()
  if (wanted === 'home') {
    const [agents, jobs, services] = await Promise.all([call('agents'), call('jobs'), call('services')])
    // Only the sample has a deployment history: the controller does not collect it yet.
    const releases = sample ? deployments(await (await fetch('sample.json')).json()) : null
    return { agents, jobs, services, releases }
  }
  return call(PAGES[wanted].call)
}

async function load() {
  const wanted = page
  try {
    const answer = await read(wanted)
    if (wanted !== page) return
    data = answer
    problem = ''
  } catch (error) {
    if (wanted !== page) return
    data = wanted === 'home' ? null : []
    problem = explain(error)
  }
  render()
}

function route() {
  const wanted = location.hash.slice(1)
  page = wanted in PAGES ? wanted : 'home'
  data = null
  problem = ''
  $('search').value = ''
  render()
  load()
}

$('search').addEventListener('input', render)
$('environment').addEventListener('change', (event) => {
  environment = event.target.value
  render()
})
for (const choice of document.querySelectorAll('[data-language]'))
  choice.addEventListener('click', () => {
    language = choice.dataset.language
    localStorage.setItem('language', language)
    render()
  })

let chosen = 0

// Every entry runs what its button runs, so the rights are the same.
function entries() {
  const pages = Object.keys(PAGES).map((name) => ({ label: t(name), run: () => (location.hash = name) }))
  const actions = call ? [['place', () => place()], ['enrol', enrol], ['create', createApp], ['newJob', submit], ['addRule', addRule], ['refresh', load]] : []
  return [
    ...pages,
    ...actions.map(([name, run]) => ({ label: t(name), run })),
    { label: t('theme'), run: toggleTheme },
  ]
}

function choose(entry) {
  $('palette').close()
  entry?.run()
}

function suggest() {
  const list = found(entries(), $('palette-query').value)
  chosen = Math.min(chosen, Math.max(list.length - 1, 0))
  $('palette-list').replaceChildren(
    ...(list.length
      ? list.map((entry, index) => {
          const item = element('li', entry.label)
          item.setAttribute('role', 'option')
          item.setAttribute('aria-selected', String(index === chosen))
          item.addEventListener('click', () => choose(entry))
          return item
        })
      : [element('li', t('noMatch'), 'muted')]),
  )
}

function openPalette() {
  $('palette-query').value = ''
  chosen = 0
  suggest()
  $('palette').showModal()
}

$('bell').addEventListener('click', () => (location.hash = 'alerts'))
$('theme').addEventListener('click', toggleTheme)
$('command').addEventListener('click', () => openPalette())
$('palette-query').addEventListener('input', () => {
  chosen = 0
  suggest()
})
$('palette-query').addEventListener('keydown', (event) => {
  const list = found(entries(), $('palette-query').value)
  if (event.key === 'Enter') {
    event.preventDefault()
    choose(list[chosen])
  } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    chosen = step(chosen, event.key, list.length)
    suggest()
  }
})
$('palette').addEventListener('click', (event) => {
  if (event.target === $('palette')) $('palette').close()
})
for (const name of Object.keys(LOOKS))
  for (const choice of document.querySelectorAll(`button[data-${name}]`))
    choice.addEventListener('click', () => prefer(name, choice.dataset[name]))
$('dialog-cancel').addEventListener('click', () => $('dialog').close())
document.addEventListener('keydown', (event) => {
  const wanted = opens(event, event.target.tagName, $('dialog').open || $('palette').open)
  if (wanted) {
    event.preventDefault()
    if (wanted === 'prefs') $('prefs').togglePopover()
    else if (wanted === 'alerts') location.hash = 'alerts'
    else if (wanted === 'create') call && !sample && createApp()
    else openPalette()
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
    event.preventDefault()
    $('search').focus()
  }
})
window.addEventListener('hashchange', route)
// Not while a dialog is open or a control in the table has the focus.
setInterval(() => {
  const busy = $('dialog').open || $('rows').contains(document.activeElement)
  if (!document.hidden && !busy && call && !sample && ['home', 'alerts', 'machines', 'jobs'].includes(page)) load()
  else if (!busy && !document.hidden && call) attention().catch(() => ring(0))
}, REFRESH)

Object.keys(LOOKS).forEach((name) => look(name))
route()
if (call) attention().catch(() => ring(0))
