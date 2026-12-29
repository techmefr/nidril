import { messages } from './i18n.mjs'
import { deployments, filterRows, summary } from './model.mjs'

const $ = (id) => document.getElementById(id)
const sample = new URLSearchParams(location.search).has('demo')
let language = localStorage.getItem('language') ?? (navigator.language.startsWith('fr') ? 'fr' : 'en')
let report = null
let failed = false

const t = (key) => messages[language][key]

function element(tag, text, className) {
  const node = document.createElement(tag)
  if (text !== undefined) node.textContent = text
  if (className) node.className = className
  return node
}

const seconds = (value) =>
  value === null ? '—' : value < 60 ? `${value} s` : `${Math.floor(value / 60)} min ${value % 60} s`

const when = (at) =>
  new Intl.DateTimeFormat(language, { dateStyle: 'medium', timeStyle: 'short' }).format(at * 1000)

function translate() {
  document.documentElement.lang = language
  $('language').value = language
  for (const node of document.querySelectorAll('[data-i18n]')) node.textContent = t(node.dataset.i18n)
  for (const node of document.querySelectorAll('[data-i18n-label]'))
    node.setAttribute('aria-label', t(node.dataset.i18nLabel))
  $('search').placeholder = t('shortcut')
}

function row(item) {
  const tr = element('tr')
  const name = element('th')
  name.scope = 'row'
  name.append(element('b', item.application), element('code', item.revision.slice(0, 7)))
  if (item.live) name.append(element('em', t('live')))
  const state = element('td')
  state.append(element('span', t(item.state), `badge ${item.state}`))
  tr.append(
    name,
    element('td', t(item.kind)),
    state,
    element('td', seconds(item.duration)),
    element('td', when(item.at)),
  )
  return tr
}

function stat(label, value) {
  const box = element('div')
  box.append(element('dt', label), element('dd', value), element('dd', t('sevenDays'), 'muted'))
  return box
}

function render() {
  translate()
  const all = report ? deployments(report) : []
  const shown = filterRows(all, $('search').value, $('state').value)
  const totals = summary(all, report?.generatedAt ?? 0)
  $('stats').replaceChildren(
    stat(t('statSucceeded'), String(totals.succeeded)),
    stat(t('statUnconfirmed'), String(totals.unconfirmed)),
    stat(t('statRestored'), String(totals.restored)),
    stat(t('statDuration'), seconds(totals.averageDuration)),
  )
  $('rows').replaceChildren(...shown.map(row))
  $('count').textContent = t('count').replace('{n}', String(shown.length))
  let message = ''
  if (failed) message = t('error')
  else if (!report) message = t('loading')
  else if (!all.length) message = t('empty')
  else if (!shown.length) message = t('noMatch')
  $('message').textContent = message
  $('updated').textContent = report ? `${t('updated')} : ${when(report.generatedAt)}` : ''
  $('sample').hidden = !sample
}

$('search').addEventListener('input', render)
$('state').addEventListener('change', render)
$('language').addEventListener('change', (event) => {
  language = event.target.value
  localStorage.setItem('language', language)
  render()
})
$('theme').addEventListener('click', () => {
  const dark = matchMedia('(prefers-color-scheme: dark)').matches
  const now = document.documentElement.dataset.theme ?? (dark ? 'dark' : 'light')
  document.documentElement.dataset.theme = now === 'dark' ? 'light' : 'dark'
  localStorage.setItem('theme', document.documentElement.dataset.theme)
})
document.addEventListener('keydown', (event) => {
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
    event.preventDefault()
    $('search').focus()
  }
})

const theme = localStorage.getItem('theme')
if (theme) document.documentElement.dataset.theme = theme
render()
try {
  const answer = await fetch(sample ? 'sample.json' : 'report.json', { cache: 'no-store' })
  if (!answer.ok) throw new Error(String(answer.status))
  report = await answer.json()
} catch {
  failed = true
}
render()
