import { client, takeToken } from './api.mjs'
import { demo } from './demo.mjs'
import { messages, RIGHT_TO_LEFT } from './i18n.mjs'
import * as facts from './facts.mjs'
import { deployments } from './model.mjs'
import { found, opens, step } from './palette.mjs'
import { COPY_DELAYS, screens } from './screens.mjs'
import { readDotenv } from './dotenv.mjs'
import { isValue, isVariable, seal } from './seal.mjs'
import { PORTS, SOCKETS, digestFor } from './lend.mjs'
import * as views from './views.mjs'
import { wizard } from './wizard.mjs'

const $ = (id) => document.getElementById(id)
const sample = new URLSearchParams(location.search).has('demo')
const token = takeToken(location, history, sessionStorage)
const call = sample ? demo : token ? client(token, fetch.bind(window)) : null
const REFRESH = 10000
const SAMPLES_KEPT = 60
const ASK_EVERY = 1000
const ASK_TIMES = 60
// A publisher tells where it is every five seconds.
const ROLLOUT_DELAY = 7000
const ASKED_TOGETHER = 6
const TOAST_TIME = 6000
const AWAITING = 'awaiting_approval'
const JOB_ENDS = ['succeeded', 'failed', 'cancelled', 'unknown']

const preferred = navigator.language.slice(0, 2)
let language = localStorage.getItem('language') ?? (preferred in messages ? preferred : 'en')
let page = 'home'
let data = null
let problem = ''
let principal = ''
let environment = ''
let params = []
let query = ''
let isMeasuring = false
let isReachable = true
const samples = []
const outputs = new Map()

// The first of each list is what a new visitor gets.
const LOOKS = {
  theme: ['dark', 'light', 'auto'],
  palette: ['pulse', 'iris', 'carbon', 'orchid', 'dracula'],
  type: ['asap', 'space', 'manrope', 'plex'],
  mode: ['essential', 'expert'],
  graph: ['led', 'curve'],
  flaws: ['columns', 'list'],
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

function speak(wanted) {
  language = wanted
  localStorage.setItem('language', language)
  render()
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
    const label = element('label', field.label ?? t(field.name))
    const input = element(field.options ? 'select' : field.type === 'area' ? 'textarea' : 'input')
    input.name = field.name
    if (field.options) {
      for (const value of field.options) {
        const option = element('option', field.labels?.[value] ?? (field.isRaw ? value : t(value)))
        option.value = value
        input.append(option)
      }
    } else if (field.type === 'area') {
      input.className = 'masked'
      input.rows = 6
      input.spellcheck = false
      input.autocomplete = 'off'
    } else {
      input.type = field.type ?? 'text'
      input.required = !field.optional
      input.autocomplete = field.type === 'password' ? 'new-password' : 'off'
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
      for (const input of $('fields').querySelectorAll('input, select, textarea')) {
        values[input.name] = input.type === 'file' ? input.files[0] : input.type === 'password' || input.type === 'textarea' ? input.value : input.value.trim()
      }
      finish(values)
    }
    // The end of a previous dialog is told late, once this one is open.
    dialog.onclose = () => {
      if (!dialog.open) finish(null)
    }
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
  const full = facts.overQuota(error.reason)
  if (full) return t('overQuota').replace('{place}', full.place).replace('{most}', full.most)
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

const titleFields = ({ name, tags }) => [
  { name: 'calledName', value: name ?? '', optional: true },
  { name: 'itsTags', value: tags.join(', '), optional: true },
]

// A project and its environments are named one at a time.
async function namePlace(places) {
  const labels = places.map((one) => [one.organisation, one.project, one.environment].filter(Boolean).join(' / '))
  const chosen = await ask(t('placeEdit'), t('next'), [{ name: 'placeWhich', options: places.map((_, index) => String(index)), labels, value: '0' }], t('placeEditHelp'))
  if (!chosen) return
  const index = Number(chosen.placeWhich)
  const one = places[index]
  const fields = [...titleFields(one), { name: 'quotaLimit', type: 'number', value: one.quota ?? '', optional: true }]
  const values = await ask(`${t('placeEdit')} · ${labels[index]}`, t('configure'), fields, `${t('renameHelp')}\n${t('quotaHelp')}`)
  if (!values) return
  const tags = facts.tagsOf(values.itsTags)
  if (!tags) return toast('failed', t('refused'), t('badTags'))
  const spot = { organisation: one.organisation, project: one.project, ...(one.environment ? { environment: one.environment } : {}) }
  const quota = values.quotaLimit === '' ? null : Number(values.quotaLimit)
  const isRenamed = values.calledName !== (one.name ?? '') || tags.join() !== one.tags.join()
  if (isRenamed && !(await change('rename', { ...spot, name: values.calledName, tags }))) return
  if (quota !== one.quota) await change('quota', { ...spot, applications: quota })
}

async function nameService({ agent, name, title, tags: former }) {
  const fields = titleFields({ name: title === name ? '' : title, tags: former })
  const values = await ask(`${t('serviceRename')} · ${name}`, t('configure'), fields, `${name} · ${agent}\n${t('renameHelp')}`)
  if (!values) return
  const tags = facts.tagsOf(values.itsTags)
  if (!tags) return toast('failed', t('refused'), t('badTags'))
  await change('rename', { agent, service: name, name: values.calledName, tags })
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

async function createApp(kind, template = null) {
  if (!call) return
  try {
    const agents = await call('agents')
    const may = (agent, change) => facts.capabilities(data?.readings?.get(facts.readingKey(agent.agent, 'capabilities'))?.output).changes.includes(change)
    const closed = (agent) => {
      const known = data?.readings?.get(facts.readingKey(agent.agent, 'capabilities'))
      return known !== undefined && !facts.capabilities(known.output).changes.includes('create')
    }
    const wanted = await wizard({ t, element, button, dialog: $('wizard'), agents: agents.filter((agent) => !closed(agent)), kind, template, opened: agents.filter((agent) => may(agent, 'public')).map((one) => one.agent) })
    if (wanted && await send(wanted.agent, wanted.action) && wanted.route) await send(wanted.agent, wanted.route)
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  }
}

// The repository says what it takes: read by the host, shown here, then done in one go.
async function createFromRecipe(hosts) {
  const values = await ask(t('recipeOf'), t('recipeRead'), [{ name: 'agent', options: hosts, isRaw: true, value: hosts[0] }, { name: 'name' }, { name: 'source', value: 'https://' }, { name: 'branch', value: 'main' }], t('recipeOfHelp'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  toast('running', t('recipeReading'), values.source)
  try {
    const job = await settle(values.agent, `propose ${values.name} ${values.source} ${values.branch}`)
    const met = facts.recognised(job?.state === 'succeeded' ? job.output : '')
    const named = ({ kind, detail }) => [kind === 'procfile' ? 'Procfile' : t(kind), detail].filter(Boolean).join(' · ')
    const besides = [...(met.unhandled.length ? ['', t('recipeUnhandled'), ...met.unhandled.map((one) => `· ${one}`)] : []), ...(met.notes.length ? ['', t('recipeBesides'), ...met.notes.map((one) => `· ${t(`recognised_${one}`)}`)] : [])]
    let read = job?.state === 'succeeded' ? facts.proposal(job.output) : null
    let kind = met.kind
    if (met.choices.length) {
      const options = met.choices.map((_, at) => String(at))
      const labels = Object.fromEntries(met.choices.map((choice, at) => [at, named(choice)]))
      const chosen = await ask(t('recipeOf'), t('next'), [{ name: 'recipeWhich', options, labels, value: options[0] }], [t('recipeSeveral'), ...besides].join('\n'))
      if (!chosen) return
      kind = met.choices[Number(chosen.recipeWhich)]
      read = kind.plan
    }
    if (!read) return toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
    const needs = read.needs.length ? ['', t('recipeNeeds'), ...read.needs.map(({ name, text }) => `· ${name} ${text && `(${text})`}`)] : []
    const left = read.left.length ? ['', t('recipeLeft'), ...read.left.map(({ at, why }) => `· ${at}: ${t(`left_${why}`)}`)] : []
    const text = [`${values.name} · ${values.agent}`, kind ? `${t('recipeIs')} ${named(kind)}` : read.about, '', t('recipeDoes'), ...read.steps.map((step) => `· ${step}`), ...needs, ...left, ...(met.choices.length ? [] : besides)].join('\n')
    if (await ask(t('recipeOf'), t('recipeDo'), [], text)) await send(values.agent, read.action)
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  }
}

// Each order waits for the one before: none of them may reach an application that
// was there already under this name.
async function cloneApp({ agent, name, hosts, secrets }) {
  const title = `${t('clone')} · ${name}`
  const values = await ask(title, t('preview'), [{ name: 'name' }, { name: 'agent', options: hosts, isRaw: true, value: hosts.includes(agent) ? agent : hosts[0] }], t('cloneHelp'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  try {
    const job = await settle(agent, `clone ${name} ${values.name}`)
    const plan = job?.state === 'succeeded' ? facts.cloning(job.output) : null
    if (!plan) return toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
    const needs = ['', t('cloneNeeds'), ...(secrets === null ? [t('cloneUnknown')] : secrets.length ? secrets.map((one) => `· ${one}`) : ['—'])]
    const without = plan.without.length ? ['', t('cloneWithout'), ...plan.without.map((one) => `· ${t(`without_${one}`)}`)] : []
    const text = [`${values.name} · ${values.agent}`, '', t('cloneDoes'), ...plan.steps.map((step) => `· ${step}`), ...needs, ...without].join('\n')
    if (!(await ask(title, t('recipeDo'), [], text))) return
    for (const [at, action] of plan.actions.entries()) {
      const made = await settle(values.agent, action)
      if (made?.state === 'succeeded') continue
      const rest = plan.actions.slice(at + 1)
      toast(made?.state === AWAITING ? 'running' : 'failed', t(made?.state ?? 'unconfirmed'), made?.output ?? title)
      if (rest.length) await ask(title, '', [], [t('cloneRest'), '', ...rest].join('\n'))
      return await load()
    }
    toast('succeeded', t('sent'), t('sentHelp'))
    await load()
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  }
}

function toast(tone, title, text) {
  const pictures = { succeeded: 'check', failed: 'warning', running: 'activity' }
  const note = element('div', null, `toast ${tone}`)
  const mark = element('i', null, `icon ${pictures[tone]}`)
  mark.setAttribute('aria-hidden', 'true')
  const words = element('div')
  words.append(element('b', title), element('p', text, 'muted'))
  const close = button('×', () => note.remove())
  close.setAttribute('aria-label', t('close'))
  note.append(mark, words, close)
  $('toasts').append(note)
  setTimeout(() => note.remove(), TOAST_TIME)
}

async function send(agent, action) {
  try {
    await call('submit', { agent, key: crypto.randomUUID(), action })
    toast('succeeded', t('sent'), t('sentHelp'))
    await load()
    return true
  } catch (error) {
    toast('failed', t('refused'), explain(error))
    return false
  }
}

const pause = (time) => new Promise((resolve) => setTimeout(resolve, time))

async function settle(agent, action) {
  const { id } = await call('submit', { agent, key: crypto.randomUUID(), action })
  return ended(id)
}

async function ended(id) {
  for (let turn = 0; turn < ASK_TIMES; turn += 1) {
    const job = await call('job', { id })
    if (JOB_ENDS.includes(job.state) || job.state === AWAITING) return job
    await pause(ASK_EVERY)
  }
  return null
}

async function settleAll(requests) {
  let refusal = null
  for (let from = 0; from < requests.length; from += ASKED_TOGETHER) {
    const group = requests.slice(from, from + ASKED_TOGETHER)
    const ends = await Promise.allSettled(group.map(({ agent, action }) => settle(agent, action)))
    refusal ??= ends.find((end) => end.status === 'rejected')?.reason ?? null
  }
  if (refusal) throw refusal
}

async function measureHost(agent) {
  const answer = await settle(agent, 'capabilities')
  if (answer?.state !== 'succeeded') return
  const { changes } = facts.capabilities(answer.output)
  const wanted = [{ agent, action: 'ports' }, ...facts.measures(agent, answer.output)]
  if (changes.includes('create')) wanted.push({ agent, action: 'declared' })
  await settleAll(wanted)
  // Read last, so that what was decided is judged on the reports just read.
  if (facts.capabilities(answer.output).canDecide) await settle(agent, 'decisions')
}

async function measure() {
  if (!call || isMeasuring) return
  isMeasuring = true
  render()
  try {
    const agents = await call('agents')
    const ends = await Promise.allSettled(agents.filter((agent) => agent.online).map((agent) => measureHost(agent.agent)))
    const refused = ends.find((end) => end.status === 'rejected')
    if (refused) throw refused.reason
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  } finally {
    isMeasuring = false
    await load()
  }
}

async function readNow(agent, action) {
  toast('running', t('measuring'), action)
  try {
    const job = await settle(agent, action)
    if (job?.state !== 'succeeded') toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
    await load()
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  }
}

async function changeService(row, action, verb) {
  if (await ask(t(verb), t(verb), [], `${row.name} · ${row.agent} — ${action}`)) await send(row.agent, action)
}

// Both releases are named whole, and what going back does not undo is said.
async function goBack({ agent, name, current, previous }) {
  const lines = [`${name} · ${agent}`, '', `${t('today')} : ${current}`, `${t('afterwards')} : ${previous}`, '', t('rollbackData')]
  if (await ask(`${t('rollback')} · ${name}`, t('rollback'), [], lines.join('\n'))) await send(agent, `rollback ${name} ${current}`)
}

// What will change is shown before it is sent, with what is left to do by hand.
async function changeRoute({ agent, name, kind, domain, isPublic, mayPublish }) {
  const fields = [
    { name: 'address', value: domain ?? '' },
    { name: 'access', options: mayPublish ? ['reach_private', 'reach_public'] : ['reach_private'], value: isPublic && mayPublish ? 'reach_public' : 'reach_private' },
  ]
  const values = await ask(`${t('route')} · ${name}`, t('preview'), fields, t(mayPublish ? 'routeHelp' : 'publicOff'))
  if (!values) return
  const address = values.address.toLowerCase()
  if (!facts.isDomain(address)) return toast('failed', t('refused'), t('badAddress'))
  const willBePublic = values.access === 'reach_public'
  const reachOf = (isOpen) => t(isOpen ? 'reach_public' : 'reach_private')
  const preview = [
    `${t('today')} : ${domain ?? t('defaultAddress')} · ${reachOf(isPublic)}`,
    `${t('afterwards')} : ${address} · ${reachOf(willBePublic)}`,
    t('routeDns').replace('{address}', address).replace('{agent}', agent),
    ...(willBePublic ? [t('routePublic')] : []),
    ...(['image', 'status'].includes(kind) ? [] : [t('routeHook').replace('{address}', address)]),
  ]
  const action = `route ${name} ${address} ${willBePublic ? 'public' : 'private'}`
  if (await ask(`${t('route')} · ${name}`, t('route'), [], preview.join('\n'))) await send(agent, action)
}

async function changePort({ agent, port, isOpen, isListening }) {
  const title = `${t(isOpen ? 'openPort' : 'closePort')} · ${port}`
  const preview = isOpen ? [t('openHelp').replace('{agent}', agent), t(isListening ? 'portHeard' : 'portSilent'), t('providerWall')] : [t('closeHelp')]
  if (await ask(title, t(isOpen ? 'openPort' : 'closePort'), [], preview.join('\n'))) await send(agent, `${isOpen ? 'open' : 'close'} ${port}`)
}

async function changeLimit({ agent, name, rate }) {
  const values = await ask(`${t('limit')} · ${name}`, t('limit'), [{ name: 'perMinute', value: rate === null ? '' : String(rate), optional: true }], t('limitHelp'))
  if (!values) return
  const wanted = values.perMinute.trim()
  if (wanted !== '' && !facts.isRate(wanted)) return toast('failed', t('refused'), t('badRate'))
  await send(agent, `limit ${name} ${wanted || 'none'}`)
}

// Who signs in comes in, or only some groups of them.
async function requireSignin({ agent, name, isJoined, groups }) {
  const title = t(isJoined ? 'admitted' : 'join')
  const values = await ask(`${title} · ${name}`, title, [{ name: 'circles', value: groups.join(', '), optional: true }], t('circlesHelp'))
  if (!values) return
  const wanted = facts.circles(values.circles)
  if (wanted === null) return toast('failed', t('refused'), t('badCircles'))
  await send(agent, wanted.length ? `join ${name} for ${wanted.join(',')}` : `join ${name}`)
}

async function closeService({ agent, name, notice }) {
  const values = await ask(`${t('maintain')} · ${name}`, t('maintain'), [{ name: 'notice', value: notice ?? '', optional: true }], t('maintainHelp'))
  if (!values) return
  const words = values.notice.trim() === '' ? '' : facts.fewWords(values.notice)
  if (words === null) return toast('failed', t('refused'), t('badReason'))
  await send(agent, `maintain ${name} on ${words}`.trim())
}

async function allowKey({ agent, name }) {
  const values = await ask(`${t('allowKey')} · ${name}`, t('allowKey'), [{ name: 'keyLabel' }, { name: 'publicKey' }], t('allowKeyHelp'))
  if (!values) return
  const key = facts.publicKey(values.publicKey)
  if (!facts.isScript(values.keyLabel) || !key) return toast('failed', t('refused'), t('badKey'))
  await send(agent, `key ${name} ${values.keyLabel} ${key}`)
}

const NODES = ['node_usual', '22', '24', '26']

async function changeRecipe({ agent, name, settings, given }) {
  const fields = settings.map((setting) => {
    const field = { name: `recipe_${setting}`, value: (given[setting] ?? '').replaceAll(',', ', '), optional: true }
    return setting === 'node' ? { ...field, options: NODES, value: given.node ?? NODES[0] } : field
  })
  const values = await ask(`${t('recipe')} · ${name}`, t('configure'), fields, t('recipeHelp'))
  if (!values) return
  const wanted = Object.fromEntries(settings.map((setting) => [setting, values[`recipe_${setting}`] === NODES[0] ? '' : values[`recipe_${setting}`]]))
  const recipe = facts.recipe(wanted)
  if (!recipe) return toast('failed', t('refused'), t('badRecipe'))
  await send(agent, `recipe ${name} ${recipe}`)
}

async function changeExplained({ agent, name }, verb, action) {
  if (await ask(`${t(verb)} · ${name}`, t(verb), [], t(`${verb}Help`))) await send(agent, action)
}

// What a forge answered with is accepted by someone who compared it, and only so.
async function trustForge({ agent, name, forge }) {
  const print = await facts.fingerprint(forge.key).catch(() => null)
  if (!print) return toast('failed', t('refused'), t('forge_unseen'))
  const text = [`${forge.host} · ${forge.key.split(' ')[0]}`, print, t('trustForgeHelp')].join('\n\n')
  if (await ask(`${t('trustForge')} · ${name}`, t('trustForge'), [], text)) await send(agent, `trust ${name} ${forge.key}`)
}

const HOOK_BYTES = 32
const inHex = (bytes) => [...new Uint8Array(bytes)].map((byte) => byte.toString(16).padStart(2, '0')).join('')

// The secret is made here, leaves sealed for the host and is shown once, to be
// copied into the forge.
async function linkForge({ agent, key, application, name, host, settings }) {
  const title = `${t('forgeLinkTitle')} · ${name}`
  if (!(await ask(title, t('forgeLink'), [], t('forgeLinkHelp')))) return
  const secret = inHex(crypto.getRandomValues(new Uint8Array(HOOK_BYTES)))
  const sealed = await seal(key, application, 'SECRET', secret).catch(() => null)
  if (!sealed) return toast('failed', t('refused'), t('notSealed'))
  if (!(await changeVariable(agent, `set ${application} SECRET ${sealed}`, 'forgeLinked', 'forgeLinkedHelp'))) return
  const steps = [t('forgeSteps'), settings, `${t('forgeAddress')} https://${host}/hooks/git`, `${t('forgeFormat')} application/json`, `${t('forgeSecret')} ${secret}`, t('forgeEvent')]
  await ask(title, '', [], steps.join('\n\n'))
}

// Made here and shown once: the host only ever has its digest.
async function addHook({ agent, name, host }) {
  const title = `${t('addHook')} · ${name}`
  const values = await ask(title, t('addHook'), [{ name: 'hookLabel' }], t('addHookHelp'))
  if (!values) return
  if (!facts.isScript(values.hookLabel)) return toast('failed', t('refused'), t('badHook'))
  const secret = inHex(crypto.getRandomValues(new Uint8Array(HOOK_BYTES)))
  const digest = inHex(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(secret)))
  if (!(await send(agent, `hook ${name} ${values.hookLabel} ${digest}`))) return
  await ask(title, '', [], `${t('hookOnce')}\n\ncurl -X POST 'https://${host}/hooks/git?deploy=${secret}'`)
}

async function attachDatabase({ agent, name, databases }) {
  const values = await ask(`${t('attachedDatabase')} · ${name}`, t('attach'), [{ name: 'database', options: databases, value: databases[0], isRaw: true }], t('attachHelp'))
  if (values) await send(agent, `attach ${name} ${values.database}`)
}

async function borrowVariables({ agent, name, owners, hidden }) {
  const fields = [
    { name: 'borrowOwner', options: owners, value: owners[0], isRaw: true },
    { name: 'borrowStart', options: facts.PUBLIC_STARTS, value: facts.PUBLIC_STARTS[0], isRaw: true },
    { name: 'borrowAddress', value: 'API_URL', optional: true },
    { name: 'borrowNames', value: 'ANON_KEY', optional: true },
  ]
  const values = await ask(`${t('borrowed')} · ${name}`, t('borrow'), fields, [t('borrowHelp'), ...(hidden.length ? [t('borrowHidden').replace('{names}', hidden.join(', '))] : [])].join('\n'))
  if (!values) return
  const names = facts.borrowing(values.borrowNames, values.borrowStart, values.borrowAddress.trim(), hidden.includes(values.borrowOwner))
  if (names === null) return toast('failed', t('refused'), t('badBorrow'))
  await send(agent, `borrow ${name} ${values.borrowOwner} ${names}`)
}

async function mountFiles({ agent, name, owners }) {
  const values = await ask(`${t('mounted')} · ${name}`, t('mount'), [{ name: 'mountOwner', options: owners, value: owners[0], isRaw: true }, { name: 'mountFolder', value: `/${owners[0]}` }], t('mountHelp'))
  if (!values) return
  if (!facts.isMountable(values.mountFolder)) return toast('failed', t('refused'), t('badMount'))
  await send(agent, `mount ${name} ${values.mountOwner} ${values.mountFolder}`)
}

async function welcome({ agent, name }) {
  const values = await ask(`${t('brought')} · ${name}`, t('welcome'), [{ name: 'broughtPath', value: '/domains/known' }], t('broughtHelp'))
  if (!values) return
  const path = values.broughtPath.trim()
  if (!facts.isOwnPath(path)) return toast('failed', t('refused'), t('badScrape'))
  await send(agent, `welcome ${name} ${path}`)
}

async function scrape({ agent, name }) {
  const values = await ask(`${t('scraped')} · ${name}`, t('scrape'), [{ name: 'scrapePath', value: '/metrics' }], t('scrapeHelp'))
  if (!values) return
  const path = values.scrapePath.trim()
  if (!facts.isOwnPath(path)) return toast('failed', t('refused'), t('badScrape'))
  await send(agent, `scrape ${name} ${path}`)
}

const RULE_HOWS = Object.fromEntries(facts.RECKONINGS.map((how) => [`rule_${how}`, how]))
const minutes = (count) => new Intl.NumberFormat(document.documentElement.lang, { style: 'unit', unit: 'minute', unitDisplay: 'long' }).format(count)
const RULE_SIDES = { rule_above: 'above', rule_below: 'below' }

// Tried over what is kept first: nobody turns on an alert that would have rung all week.
async function ruleMeasure({ agent, name }) {
  const title = `${t('ruleNew')} · ${name}`
  const values = await ask(title, t('ruleTry'), [
    { name: 'name' },
    { name: 'ruleHow', options: Object.keys(RULE_HOWS), value: 'rule_share' },
    { name: 'ruleWhat' },
    { name: 'ruleWhole', optional: true },
    { name: 'ruleWindow', options: facts.WINDOWS, labels: Object.fromEntries(facts.WINDOWS.map((one) => [one, minutes(Number.parseInt(one, 10))])), value: '5m' },
    { name: 'ruleSide', options: Object.keys(RULE_SIDES), value: 'rule_above' },
    { name: 'ruleBound' },
  ], t('ruleHelp'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  const rule = facts.ruleText({ how: RULE_HOWS[values.ruleHow], measure: values.ruleWhat.trim(), whole: values.ruleWhole.trim(), window: values.ruleWindow, side: RULE_SIDES[values.ruleSide], bound: values.ruleBound.trim().replace(',', '.') })
  if (!rule) return toast('failed', t('refused'), t('badRule'))
  let job = null
  try {
    job = await settle(agent, `foresee ${name} ${rule}`)
  } catch (error) {
    return toast('failed', t('refused'), error.message)
  }
  const past = job?.state === 'succeeded' ? facts.foreseen(job.output) : null
  if (!past) return toast('failed', t('refused'), t('ruleUntried'))
  const told = past.points
    ? [`${t('ruleTried')} ${when(past.from)}`, `${t('ruleFired')} ${past.fired}`, `${t('ruleMinutes')} ${minutes(past.minutes)}`, ...(past.last === null ? [] : [`${t('ruleLast')} ${when(past.last)}`]), `${t('ruleRange')} ${past.least} – ${past.most}`]
    : [t('ruleNothing')]
  if (await ask(title, t('ruleTurnOn'), [], told.join('\n'))) await send(agent, `rule ${name} ${values.name} ${rule}`)
}

async function showFigure({ agent, name }) {
  const fields = [{ name: 'figureLabel' }, { name: 'figurePath', value: '/api/stats' }, { name: 'figureField' }, { name: 'figureHeader', optional: true }, { name: 'figureVariable', optional: true }]
  const values = await ask(`${t('figureNew')} · ${name}`, t('figureNew'), fields, t('figureHelp'))
  if (!values) return
  if (!facts.isName(values.figureLabel)) return toast('failed', t('refused'), t('badName'))
  const figure = facts.figureText({ path: values.figurePath.trim(), field: values.figureField.trim(), header: values.figureHeader.trim(), variable: values.figureVariable.trim() })
  if (!figure) return toast('failed', t('refused'), t('badFigure'))
  await send(agent, `indicate ${name} ${values.figureLabel} ${figure}`)
}

const keepBoard = (board) => change('board', board)
const withPanels = (board, panels) => keepBoard({ version: board.version, name: board.name, panels })

async function newBoard() {
  const values = await ask(t('boardNew'), t('boardNew'), [{ name: 'name' }], t('boardNewHelp'))
  if (!values) return
  if (!facts.isBoardName(values.name)) return toast('failed', t('refused'), t('badName'))
  if (data.boards.some(({ name }) => name === values.name)) return toast('failed', t('refused'), t('boardTaken'))
  if (await keepBoard({ version: 1, name: values.name, panels: [] })) location.hash = `boards/${values.name}`
}

// One of the same name is replaced only when it is said so.
async function importBoard() {
  const values = await ask(t('boardImport'), t('boardImport'), [{ name: 'boardFile', type: 'file' }], t('boardImportHelp'))
  if (!values?.boardFile) return
  const board = facts.boardOfFile(await values.boardFile.text())
  if (!board) return toast('failed', t('refused'), t('badBoard'))
  const isTaken = data.boards.some(({ name }) => name === board.name)
  if (isTaken && !(await ask(t('boardImport'), t('boardReplace'), [], `${board.name}\n${t('boardReplaceHelp')}`))) return
  if (await keepBoard(board)) location.hash = `boards/${board.name}`
}

async function removeBoard({ name }) {
  if (await ask(`${t('boardRemove')} · ${name}`, t('boardRemove'), [], t('boardRemoveHelp'))) await change('unboard', { name })
}

const PANEL_KINDS = { panelMeasure: 'measure', panelHost: 'host', panelJournal: 'journal' }
const HOURS_OPTIONS = facts.BOARD_HOURS.map((hours) => `last_${hours}`)

async function newPanel(board, { rows, agents }) {
  const first = await ask(`${t('panelNew')} · ${board.name}`, t('next'), [{ name: 'panelKind', options: Object.keys(PANEL_KINDS), value: 'panelHost' }])
  if (!first) return
  const kind = PANEL_KINDS[first.panelKind]
  const services = kind === 'journal' ? rows.filter((row) => row.readable) : rows.filter((row) => row.made)
  const places = kind === 'host' ? agents.map(({ agent }) => ({ agent, label: agent })) : services.map(({ agent, name }) => ({ agent, name, label: `${name} · ${agent}` }))
  if (!places.length) return toast('failed', t('refused'), t('neverMeasured'))
  const hours = { name: 'panelHours', options: HOURS_OPTIONS, value: 'last_24' }
  const own = {
    host: [{ name: 'panelShare', options: facts.HOST_SHARES, labels: { cpu: t('load'), memory: t('memory'), disk: t('disk_disk') }, value: 'cpu' }, hours],
    journal: [{ name: 'panelWords', optional: true }],
    measure: [
      { name: 'ruleHow', options: Object.keys(RULE_HOWS), value: 'rule_rate' },
      { name: 'ruleWhat' },
      { name: 'ruleWhole', optional: true },
      { name: 'ruleWindow', options: facts.WINDOWS, labels: Object.fromEntries(facts.WINDOWS.map((one) => [one, minutes(Number.parseInt(one, 10))])), value: '5m' },
      hours,
    ],
  }[kind]
  const values = await ask(`${t('panelNew')} · ${t(first.panelKind)}`, t('panelNew'), [{ name: 'panelTitle' }, { name: 'panelPlace', options: places.map((_, index) => String(index)), labels: places.map(({ label }) => label), value: '0' }, ...own], kind === 'measure' ? t('panelMeasureHelp') : '')
  if (!values) return
  const place = places[Number(values.panelPlace)]
  const panel = { kind, title: values.panelTitle, host: place.agent }
  if (kind !== 'host') panel.application = place.name
  if (kind === 'journal') panel.words = values.panelWords
  else {
    panel.measure = kind === 'host' ? values.panelShare : facts.reckoningText({ how: RULE_HOWS[values.ruleHow], measure: values.ruleWhat, whole: values.ruleWhole, window: values.ruleWindow })
    panel.hours = Number(values.panelHours.slice('last_'.length))
  }
  if (panel.measure === null) return toast('failed', t('refused'), t('badRule'))
  await withPanels(board, [...board.panels, panel])
}

const movePanel = (board, index) => withPanels(board, board.panels.toSpliced(index - 1, 2, board.panels[index], board.panels[index - 1]))

async function removePanel(board, index) {
  if (await ask(`${t('removeVariable')} · ${board.panels[index].title}`, t('removeVariable'), [], board.name)) await withPanels(board, board.panels.toSpliced(index, 1))
}

async function readBoard(places) {
  if (!call || isMeasuring) return
  isMeasuring = true
  render()
  try {
    await settleAll(places)
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  } finally {
    isMeasuring = false
    await load()
  }
}

async function connectShare({ agent, name, shares }) {
  const values = await ask(`${t('netShares')} · ${name}`, t('connectShare'), [{ name: 'shareName', options: shares, value: shares[0], isRaw: true }, { name: 'mountFolder', value: `/${shares[0]}` }], t('sharesHelp'))
  if (!values) return
  if (!facts.isMountable(values.mountFolder)) return toast('failed', t('refused'), t('badMount'))
  await send(agent, `connect ${name} ${values.shareName} ${values.mountFolder}`)
}

const SLEEPS = { sleep_5: '5', sleep_15: '15', sleep_60: '60', sleep_360: '360' }

async function changeSleep({ agent, name, minutes }) {
  const options = [...Object.keys(SLEEPS), ...(minutes ? ['sleep_off'] : [])]
  const value = Object.keys(SLEEPS).find((one) => SLEEPS[one] === minutes) ?? 'sleep_15'
  const values = await ask(`${t('sleep')} · ${name}`, t('configure'), [{ name: 'sleepAfter', options, value }], t('sleepHelp'))
  if (values) await send(agent, `sleep ${name} ${SLEEPS[values.sleepAfter] ?? 'off'}`)
}

async function changeProxy({ agent, name, bounds }) {
  const fields = [{ name: 'bodySize', value: String(bounds?.body ?? 10) }, { name: 'answerDelay', value: String(bounds?.seconds ?? 60) }]
  const values = await ask(`${t('proxy')} · ${name}`, t('configure'), fields, t('proxyHelp'))
  if (!values) return
  const [body, seconds] = [values.bodySize.trim(), values.answerDelay.trim()]
  if (!facts.isBody(body) || !facts.isDelay(seconds)) return toast('failed', t('refused'), t('badBounds'))
  await send(agent, `proxy ${name} ${body} ${seconds}`)
}

async function movePath({ agent, name, move }) {
  const fields = [...(move ? [] : [{ name: 'movedFrom', value: '' }]), { name: 'movedTo', value: move?.to ?? '' }, { name: 'movedFor', options: ['movedForGood', 'movedForNow'], value: move?.isPermanent === false ? 'movedForNow' : 'movedForGood' }]
  const values = await ask(`${t('forward')} · ${name}${move ? ` ${move.from}` : ''}`, t('forward'), fields, t('forwardHelp'))
  if (!values) return
  const [from, to] = [move?.from ?? values.movedFrom.trim(), values.movedTo.trim()]
  if (!facts.isMove(from, to)) return toast('failed', t('refused'), t('badMove'))
  await send(agent, `forward ${name} ${from} ${to} ${values.movedFor === 'movedForNow' ? 'temporary' : 'permanent'}`)
}

async function cachePath({ agent, name, path, seconds }) {
  const fields = [...(path ? [] : [{ name: 'cachedPath', value: '/assets/*' }]), { name: 'cachedSeconds', value: String(seconds ?? 3600) }]
  const values = await ask(`${t('cachePath')} · ${name}${path ? ` ${path}` : ''}`, t('cachePath'), fields, t('cacheHelp'))
  if (!values) return
  const [wanted, delay] = [path ?? values.cachedPath.trim(), values.cachedSeconds.trim()]
  if (!facts.isCached(wanted, delay)) return toast('failed', t('refused'), t('badCached'))
  await send(agent, `cache ${name} ${wanted} ${delay}`)
}

async function answerPath({ agent, name, targets, closed }) {
  const fields = [{ name: 'answeredPath', value: '/api' }, { name: 'answeredBy', options: targets, value: targets[0], isRaw: true }, { name: 'answeredSees', options: ['seesWhole', 'seesRest'], value: 'seesWhole' }]
  const values = await ask(`${t('answeredPaths')} · ${name}`, t('path'), fields, t('pathHelp'))
  if (!values) return
  const [path, target] = [values.answeredPath.trim(), values.answeredBy]
  if (!facts.isAnswered(path)) return toast('failed', t('refused'), t('badPath'))
  const isOpening = closed.includes(target)
  if (isOpening && !(await ask(`${t('path')} · ${name}${path}`, t('pathOpen'), [], t('pathOpenHelp').replace('{name}', target).replace('{path}', path)))) return
  await send(agent, `path ${name} ${path} ${target}${values.answeredSees === 'seesRest' ? ' strip' : ''}${isOpening ? ' public' : ''}`)
}

async function addHeader({ agent, name, header, value }) {
  const values = await ask(`${t('header')} · ${name}`, t('header'), [{ name: 'headerName', value: header ?? '' }, { name: 'headerValue', value: value ?? '' }], t('headerHelp'))
  if (!values) return
  const [wanted, text] = [values.headerName.trim(), values.headerValue.trim().replace(/\s+/g, ' ')]
  if (!facts.isHeader(wanted) || !facts.isHeaderValue(text)) return toast('failed', t('refused'), t('badHeader'))
  await send(agent, `header ${name} ${wanted} ${text}`)
}

const STEP_PACES = { step_hand: 'by-hand', step_15: '15', step_60: '60', step_360: '360', step_1440: '1440' }
const USUAL_STEPS = '10, 50, 100'

async function changeStages({ agent, name, plan }) {
  const paces = [...Object.keys(STEP_PACES), ...(plan ? ['step_off'] : [])]
  const pace = Object.keys(STEP_PACES).find((one) => STEP_PACES[one] === plan?.pace) ?? 'step_hand'
  const fields = [{ name: 'shares', value: plan?.steps.replaceAll(',', ', ') ?? USUAL_STEPS }, { name: 'stepPace', options: paces, value: pace }]
  const values = await ask(`${t('stages')} · ${name}`, t('stages'), fields, t('stagesHelp'))
  if (!values) return
  if (values.stepPace === 'step_off') return send(agent, `stages ${name} off`)
  const steps = facts.stepsOf(values.shares)
  if (steps === null) return toast('failed', t('refused'), t('badSteps'))
  await send(agent, `stages ${name} ${steps} ${STEP_PACES[values.stepPace]}`)
}

const KEPT_FOR = { kept_10: '10', kept_60: '60', kept_360: '360', kept_1440: '1440' }

async function changePages({ agent, name, minutes }) {
  const options = [...Object.keys(KEPT_FOR), ...(minutes ? ['kept_off'] : [])]
  const value = Object.keys(KEPT_FOR).find((one) => KEPT_FOR[one] === minutes) ?? 'kept_60'
  const values = await ask(`${t('openPages')} · ${name}`, t('configure'), [{ name: 'keptFor', options, value }], t('openPagesHelp'))
  if (values) await send(agent, `pages ${name} ${KEPT_FOR[values.keptFor] ?? 'off'}`)
}

// The host answers once it is asked: what it made of it is read a moment later.
async function orderRollout(agent, action, reading = 'stages') {
  toast('running', t('sent'), action)
  try {
    const job = await settle(agent, action)
    if (job?.state === 'succeeded') {
      await new Promise((resolve) => setTimeout(resolve, ROLLOUT_DELAY))
      await settle(agent, reading)
      toast('succeeded', t('rolloutAsked'), t('rolloutAskedHelp'))
    } else if (job?.state === AWAITING) toast('running', t(AWAITING), t('rolloutWaits'))
    else toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
    await load()
    return job?.state ?? null
  } catch (error) {
    toast('failed', t('refused'), explain(error))
    return null
  }
}

async function advanceRollout({ agent, name, release, share, then, held }) {
  const warning = held ? `\n${t(`held_${held}`)}` : ''
  const text = `${name} · ${agent}\n${share} % → ${then} %${warning}\n${t('advanceHelp')}`
  if (await ask(`${t('advance')} · ${name}`, t('advance'), [], text)) await orderRollout(agent, `advance ${name} ${release} ${share}`)
}

async function abandonRollout({ agent, name, release }) {
  if (await ask(`${t('abandon')} · ${name}`, t('abandon'), [], `${name} · ${agent}\n${t('abandonHelp')}`)) await orderRollout(agent, `abandon ${name} ${release}`)
}

const USUAL_WIDTHS = '128, 256, 384, 640, 828, 1080, 1200, 1920, 3840'
const USUAL_QUALITY = '75'

const steerBuild = ({ agent, name, id, verb }) => askBuild(agent, name, verb, `${verb} ${name} ${id}`)
const publishNow = ({ agent, name }) => askBuild(agent, name, 'publishNow', `publish ${name}`)
// The commit and the digest are in the order: what is approved is this version and no other.
async function promotePreview({ agent, name, branch, commit, digest }) {
  const lines = [`${name} · ${agent}`, '', `${t('preview_place')} : ${branch}`, `${t('version')} : ${commit}`, `${t('digest')} : ${digest}`, '', t('promoteHelp')]
  if (await ask(`${t('promote')} · ${name}`, t('promote'), [], lines.join('\n'))) await orderRollout(agent, `promote ${name} ${branch} ${commit} ${digest}`, `builds ${name}`)
}
const TOGETHER_EVERY = 5000
const TOGETHER_TURNS = 360
const TOGETHER_START = 12
const BUILD_ENDS = ['succeeded', 'failed', 'cancelled', 'unknown']
let together = null

async function labelService({ agent, name, labels }) {
  const values = await ask(`${t('labels')} · ${name}`, t('configure'), [{ name: 'labels', value: labels.join(', '), optional: true }], t('labelsHelp'))
  if (!values) return
  const wanted = facts.circles(values.labels)
  if (wanted === null) return toast('failed', t('refused'), t('badLabels'))
  await send(agent, `label ${name} ${wanted.join(',') || 'none'}`)
}

// One order for each: each has its own right, its own job and its own end.
async function followPublication({ agent, name }) {
  const before = await settle(agent, `builds ${name}`)
  if (before?.state !== 'succeeded') return 'unread'
  if (facts.freeze(before.output, Date.now() / 1000)) return 'frozenNow'
  const last = facts.lastLive(before.output)
  const asked = await settle(agent, `publish ${name}`)
  if (asked?.state !== 'succeeded') return asked?.state ?? 'unconfirmed'
  for (let turn = 0; turn < TOGETHER_TURNS; turn += 1) {
    await pause(TOGETHER_EVERY)
    const now = await settle(agent, `builds ${name}`)
    const state = facts.answered(now?.output, last)
    if (BUILD_ENDS.includes(state)) return state
    if (state === null && now?.state === 'succeeded' && turn >= TOGETHER_START) return 'notStarted'
  }
  return 'unconfirmed'
}

async function publishTogether({ label, members }) {
  const names = members.map(({ agent, name }) => `${name} · ${agent}`).join('\n')
  if (!(await ask(`${t('together')} · ${label}`, t('publishNow'), [], `${names}\n\n${t('togetherHelp')}`))) return
  const results = members.map((one) => ({ ...one, state: 'running' }))
  together = { label, results }
  render()
  await Promise.all(results.map(async (one) => {
    one.state = await followPublication(one).catch(() => 'refused')
    render()
  }))
  const { done, rest } = facts.tally(results)
  toast(rest ? 'failed' : 'succeeded', `${t('together')} · ${label}`, t('togetherDone').replace('{done}', done).replace('{rest}', rest))
  await load()
}
const thawBuilds = ({ agent, name }) => askBuild(agent, name, 'thaw', `thaw ${name}`)

async function askBuild(agent, name, verb, action) {
  if (!(await ask(`${t(verb)} · ${name}`, t(verb), [], `${name} · ${agent}\n${t(`${verb}Help`)}`))) return
  const listed = () => facts.builds(data?.readings?.get(facts.readingKey(agent, `builds ${name}`))?.output).map((one) => one.id)
  const last = Math.max(0, ...listed())
  const state = await orderRollout(agent, action, `builds ${name}`)
  const id = Math.max(0, ...listed())
  if (state === 'succeeded' && BUILDING.includes(verb) && id > last) await watchBuild({ agent, name, id })
}

const BUILDING = ['publishNow', 'rebuild']
const WATCH_EVERY = 3000
let watched = null

// Read on from the last line, only while it is on a page that is looked at, and
// until the build is over.
async function watchBuild({ agent, name, id }) {
  const run = { agent, name, id, state: 'queued', steps: [], lines: [], next: 0, last: 0, words: '', isErrorsOnly: false, isPaused: false, isAtEnd: true, top: 0, node: null, draw: null }
  watched = run
  render()
  run.node?.scrollIntoView({ block: 'nearest' })
  let isSeenRunning = false
  while (watched === run && !(run.isRead && facts.isWatchOver(run))) {
    if (document.hidden || run.isPaused || !run.node?.isConnected) {
      await pause(ASK_EVERY)
      continue
    }
    const job = await settle(agent, `build ${name} ${id} ${run.next}`).catch((error) => ({ state: 'refused', output: explain(error) }))
    if (watched !== run) return
    const slice = job?.state === 'succeeded' ? facts.buildSlice(job.output) : null
    if (slice) {
      Object.assign(run, facts.watchedNext(run, slice), { isRead: true })
      isSeenRunning ||= !facts.isWatchOver({ ...run, next: run.last })
    } else {
      run.isPaused = true
      toast('failed', t(job?.state === 'succeeded' ? 'unconfirmed' : (job?.state ?? 'unconfirmed')), job?.output || t('noOutput'))
    }
    run.draw()
    if (run.next >= run.last && !facts.isWatchOver(run)) await pause(WATCH_EVERY)
  }
  if (watched !== run || !isSeenRunning) return
  await settle(agent, `builds ${name}`).catch(() => null)
  if (!run.node?.contains(document.activeElement)) await load()
}

// What is there now is set aside by the host: going back stays possible until it is erased.
async function restoreData({ agent, name, copies }) {
  const field = { name: 'restoreCopy', options: copies.map((one) => one.id), labels: Object.fromEntries(copies.map((one) => [one.id, `${when(one.at)} · ${one.id}`])), value: copies[0].id }
  const values = await ask(`${t('restoreIt')} · ${name}`, t('restoreIt'), [field], `${name} · ${agent}\n${t('restoreHelp')}`)
  if (values) await orderRollout(agent, `restore ${name} ${values.restoreCopy}`, 'backups')
}

async function decideRestore({ agent, name, what }) {
  const verb = what === 'undo' ? 'restoreUndo' : 'restoreKeep'
  if (await ask(`${t(verb)} · ${name}`, t(verb), [], `${name} · ${agent}\n${t(`${verb}Help`)}`)) await orderRollout(agent, `restore ${name} ${what}`, 'backups')
}

const LENT_FOR = { hours_1: '1', hours_4: '4', hours_8: '8', hours_24: '24' }
const LENT_TO = { lent_read: 'read', lent_write: 'write' }
const SCHEMES = { postgresql: 'postgresql', mariadb: 'mysql' }

// The password is drawn here and shown once: the host only ever has its digest.
async function lendDatabase({ agent, name, engine, user, own }) {
  const title = `${t('lend')} · ${name}`
  const fields = [
    { name: 'lentTo', options: Object.keys(LENT_TO), value: 'lent_read' },
    { name: 'lentFor', options: Object.keys(LENT_FOR), value: 'hours_1' },
  ]
  const values = await ask(title, t('lend'), fields, `${name} · ${agent}\n${t('lendHelp')}`)
  if (!values) return
  const secret = inHex(crypto.getRandomValues(new Uint8Array(HOOK_BYTES)))
  const digest = await digestFor(engine, secret).catch(() => null)
  if (!digest) return toast('failed', t('refused'), t('notSealed'))
  const state = await orderRollout(agent, `lend ${name} ${LENT_TO[values.lentTo]} ${LENT_FOR[values.lentFor]} ${digest}`, 'databases')
  if (state !== 'succeeded' && state !== AWAITING) return
  const port = PORTS[engine]
  const steps = [t('lentOnce'), `ssh -N -L ${port}:${SOCKETS[engine]} root@${agent}`, t('lentThen'), `${SCHEMES[engine]}://${user}:${secret}@127.0.0.1:${port}/${own}`, t('lentEnd')]
  await ask(title, '', [], steps.join('\n\n'))
}

// What goes and what comes is said before it is asked, and the host refuses if the zone moved since.
async function pointAddress({ agent, name, mark, zone, now, want, isWild }) {
  const before = now.length && !isWild ? now : [t('dnsNothing')]
  const lines = [`${name} · ${zone}`, `${t('dnsNow')} : ${before.join(', ')}`, `${t('dnsWanted')} : ${want.join(', ')}`, t('pointHereHelp')]
  if (await ask(`${t('pointHere')} · ${name}`, t('pointHere'), [], lines.join('\n'))) await orderRollout(agent, `point ${name} ${mark}`, 'dns')
}

const SYSTEM = 'system'

async function prepareSystem({ agent }) {
  if (await ask(`${t('sysPrepare')} · ${agent}`, t('sysPrepare'), [], t('sysPrepareHelp'))) await orderRollout(agent, 'upgrade prepare', SYSTEM)
}

async function applySystem({ agent, ready, count }) {
  const lines = [t('sysApplyCount').replace('{count}', String(count)), t('sysApplyHelp'), ...(ready.mustRestart ? [t('sysKernel')] : [])]
  if (await ask(`${t('sysApply')} · ${agent}`, t('sysApply'), [], lines.join('\n'))) await orderRollout(agent, `upgrade apply ${ready.id}`, SYSTEM)
}

async function returnSystem({ agent, back }) {
  if (await ask(`${t('sysBack')} · ${agent}`, t('sysBack'), [], `${t('sysDated').replace('{date}', when(back))}\n${t('sysBackHelp')}`)) await orderRollout(agent, 'upgrade back', SYSTEM)
}

async function restartHost({ agent }) {
  if (await ask(`${t('sysRestart')} · ${agent}`, t('sysRestart'), [], t('sysRestartHelp'))) await orderRollout(agent, 'upgrade restart', SYSTEM)
}

const GENERATIONS = 'generations'

async function keepGeneration({ agent, item }) {
  const title = `${t('genKeep')} · ${item.number}`
  const values = await ask(title, t('genKeep'), [{ name: 'name' }], `${agent}\n${t('genKeepHelp')}`)
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  await orderRollout(agent, `generation keep ${item.number} ${values.name}`, GENERATIONS)
}

async function releaseGeneration({ agent, item }) {
  const lines = [`${item.name} · ${agent}`, t('genReleaseHelp'), ...(item.isApart ? [t('genReleaseApart')] : [])]
  if (await ask(`${t('genRelease')} · ${item.number}`, t('genRelease'), [], lines.join('\n'))) await orderRollout(agent, `generation release ${item.number}`, GENERATIONS)
}

const SCRIPTS = 'scripts'

async function runScript({ agent, item }) {
  const fields = item.values.map(({ key, type, given, choices }) => ({ name: key, label: key, value: given ?? '', ...(choices ? { options: choices, isRaw: true } : { type: type === 'number' ? 'number' : 'text' }) }))
  const limits = item.values.filter(({ min, max }) => min !== null || max !== null).map(({ key, min, max }) => `${key} : ${min ?? '…'} – ${max ?? '…'}`)
  const values = await ask(`${t('runNow')} · ${item.name} · ${agent}`, t('runNow'), fields, [item.text, ...limits, t('scriptRunHelp')].filter(Boolean).join('\n'))
  if (!values) return
  const action = facts.scriptAction(item, values)
  if (!action) return toast('failed', t('refused'), t('scriptBadValue'))
  await orderRollout(agent, action, SCRIPTS)
}

async function stopScript({ agent, item }) {
  if (await ask(`${t('scriptStop')} · ${item.name} · ${agent}`, t('scriptStop'), [], t('scriptStopHelp'))) await orderRollout(agent, `script stop ${item.name}`, SCRIPTS)
}

async function turnScript({ agent, item }) {
  const verb = item.isSuspended ? 'resume' : 'suspend'
  if (await ask(`${t(`${verb}Task`)} · ${item.name} · ${agent}`, t(`${verb}Task`), [], t('scriptTurnHelp'))) await orderRollout(agent, `script ${verb} ${item.name}`, SCRIPTS)
}

async function unpointAddress({ agent, name }) {
  if (await ask(`${t('unpoint')} · ${name}`, t('unpoint'), [], `${name} · ${agent}\n${t('unpointHelp')}`)) await orderRollout(agent, `unpoint ${name}`, 'dns')
}

async function recallDatabase({ agent, name }) {
  if (await ask(`${t('recall')} · ${name}`, t('recall'), [], `${name} · ${agent}\n${t('recallHelp')}`)) await orderRollout(agent, `recall ${name}`, 'databases')
}

async function fillDatabase({ agent, name, dumps }) {
  const field = { name: 'dump', options: dumps.map((one) => one.name), value: dumps[0].name, isRaw: true }
  const values = await ask(`${t('fill')} · ${name}`, t('fill'), [field], `${name} · ${agent}\n${t('fillHelp')}`)
  if (values) await orderRollout(agent, `load ${name} ${values.dump}`, 'databases')
}

async function freezeBuilds({ agent, name }) {
  const fields = [{ name: 'freezeTime', options: Object.keys(facts.FREEZE_HOURS), value: 'freeze_24' }, { name: 'freezeReason' }]
  const values = await ask(`${t('freeze')} · ${name}`, t('freeze'), fields, t('freezeHelp'))
  if (!values) return
  const reason = facts.fewWords(values.freezeReason)
  if (reason === null) return toast('failed', t('refused'), t('badReason'))
  await orderRollout(agent, `freeze ${name} ${facts.FREEZE_HOURS[values.freezeTime]} ${reason}`, `builds ${name}`)
}

async function changeImages({ agent, name, sizes }) {
  const spaced = (text) => text.replaceAll(',', ', ')
  const state = { name: 'resizing', options: ['resizing_on', 'resizing_off'], value: 'resizing_on' }
  const fields = [
    ...(sizes ? [state] : []),
    { name: 'widths', value: spaced(sizes?.widths ?? USUAL_WIDTHS) },
    { name: 'qualities', value: spaced(sizes?.qualities ?? USUAL_QUALITY) },
    { name: 'imageOrigins', value: sizes?.origins.join(', ') ?? '', optional: true },
  ]
  const values = await ask(`${t('images')} · ${name}`, t('configure'), fields, t('imagesHelp'))
  if (!values) return
  if (values.resizing === 'resizing_off') return send(agent, `images ${name} off`)
  const wanted = facts.imageSizes(values.widths, values.qualities, values.imageOrigins)
  if (wanted === null) return toast('failed', t('refused'), t('badSizes'))
  await send(agent, `images ${name} ${wanted}`)
}

async function changeCopies({ agent, name, copies }) {
  const delays = Object.keys(COPY_DELAYS)
  const fields = [
    { name: 'copyDelay', options: [...delays, ...(copies ? ['copy_off'] : [])], value: delays.find((one) => COPY_DELAYS[one] === copies?.seconds) ?? 'copy_600' },
    { name: 'copyPages', value: copies?.paths.join(', ') ?? '/' },
  ]
  const values = await ask(`${t('cachedPages')} · ${name}`, t('configure'), fields, t('copiesHelp'))
  if (!values) return
  if (values.copyDelay === 'copy_off') return send(agent, `copies ${name} off`)
  const paths = facts.pagePaths(values.copyPages)
  if (paths === null) return toast('failed', t('refused'), t('badPages'))
  await send(agent, `copies ${name} ${COPY_DELAYS[values.copyDelay]} ${paths}`)
}

async function refreshPage({ agent, name, paths }) {
  const values = await ask(`${t('refreshPage')} · ${name}`, t('refreshPage'), [{ name: 'pagePath', value: paths[0] }], t('refreshHelp'))
  if (!values) return
  const page = values.pagePath.trim()
  if (!facts.isAskedPage(page, paths)) return toast('failed', t('refused'), t('badPage'))
  await orderRollout(agent, `refresh ${name} ${page}`, 'copies')
}

async function dropRelease({ agent, name, release }) {
  if (await ask(`${t('drop')} · ${name}`, t('drop'), [], `${name} · ${agent}\n${t('dropHelp')}`)) await orderRollout(agent, `drop ${name} ${release}`, 'pages')
}

const USUAL_TASKS = { before: 'migrate', after: 'warm' }

async function chooseAround({ agent, name, when, script, isImage }) {
  const values = await ask(`${t(`${when}Title`)} · ${name}`, t('before'), [{ name: 'script', value: script ?? USUAL_TASKS[when] }], t(isImage ? 'imageTaskHelp' : `${when}Help`))
  if (!values) return
  if (!facts.isScript(values.script)) return toast('failed', t('refused'), t('badScript'))
  await send(agent, `${when} ${name} ${values.script}`)
}

async function scheduleTask({ agent, name, isImage }) {
  const values = await ask(`${t('schedule')} · ${name}`, t('schedule'), [{ name: 'script' }, { name: 'pace', options: facts.PACES.map((pace) => `pace_${pace}`), value: 'pace_daily' }], t(isImage ? 'imageTaskHelp' : 'scheduleHelp'))
  if (!values) return
  if (!facts.isScript(values.script)) return toast('failed', t('refused'), t('badScript'))
  await send(agent, `schedule ${name} ${values.script} ${values.pace.slice('pace_'.length)}`)
}

async function redirectAddress({ agent, name, address }) {
  const title = `${t('redirect')} · ${name}`
  const values = await ask(title, t('preview'), [{ name: 'address' }], t('redirectHelp').replace('{address}', address))
  if (!values) return
  const wanted = values.address.trim().toLowerCase()
  if (!facts.isDomain(wanted)) return toast('failed', t('refused'), t('badAddress'))
  const preview = [`${wanted} → ${address}`, t('routeDns').replace('{address}', wanted).replace('{agent}', agent)]
  if (await ask(title, t('redirect'), [], preview.join('\n'))) await send(agent, `redirect ${name} ${wanted}`)
}

async function refuseVisitor({ agent, name }) {
  const values = await ask(`${t('refuse')} · ${name}`, t('refuse'), [{ name: 'visitor' }], t('refuseHelp'))
  if (!values) return
  const address = values.visitor.trim().toLowerCase()
  if (!facts.isVisitor(address)) return toast('failed', t('refused'), t('badVisitor'))
  await send(agent, `refuse ${name} ${address}`)
}

async function changeDecision(agent, action) {
  toast('running', t('sent'), action)
  try {
    const job = await settle(agent, action)
    if (job?.state === 'succeeded') {
      await settle(agent, 'decisions')
      toast('succeeded', t('flawDecided'), t('flawDecidedHelp'))
    } else if (job?.state === AWAITING) toast('running', t(AWAITING), t('flawWaits'))
    else toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
    await load()
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  }
}

async function decideFlaw({ agent, name, id, fixed }) {
  const fields = [
    { name: 'decision', options: facts.choices },
    { name: 'reason', options: facts.reasonsFor(fixed !== null).map((reason) => `reason_${reason}`) },
  ]
  const values = await ask(`${t('decide')} · ${id}`, t('decide'), fields, `${name} · ${agent}\n${t('decideHelp')}`)
  if (!values) return
  await changeDecision(agent, facts.decisionAction({ application: name, flaw: id, choice: values.decision, reason: values.reason.slice('reason_'.length) }))
}

async function reopenFlaw({ agent, name, id }) {
  if (await ask(`${t('reopenFlaw')} · ${id}`, t('reopenFlaw'), [], `${name} · ${agent}\n${t('reopenHelp')}`)) await changeDecision(agent, `reopen ${name} ${id}`)
}

// What does not apply is kept by the host, which answers later than the controller.
async function moveFlaw({ agent, name, id, state: former }, state, person) {
  const body = { agent, application: name, flaw: id, ...(state === former ? {} : { state }), ...(person === undefined ? {} : { person }) }
  if (state === facts.NOT_APPLICABLE && state !== former) {
    const values = await ask(`${t('flaw_not_applicable')} · ${id}`, t('moveFlaw'), [{ name: 'reason', options: facts.reasonsNotApplicable.map((reason) => `reason_${reason}`) }], `${name} · ${agent}\n${t('dropFlawHelp')}`)
    if (!values) return
    body.reason = values.reason.slice('reason_'.length)
  }
  try {
    const { job: asked } = await call('flaw', body)
    const job = asked === null ? null : await ended(asked)
    if (job?.state === 'succeeded') await settle(agent, 'decisions')
    if (asked === null || job?.state === 'succeeded') toast('succeeded', t('flawMoved'), `${id} · ${t(`flaw_${state}`)}`)
    else if (job?.state === AWAITING) toast('running', t(AWAITING), t('flawWaits'))
    else toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
    await load()
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  }
  $('screen').querySelector(`[data-flaw="${CSS.escape(`${agent} ${name} ${id}`)}"]`)?.focus()
}

async function followFlaw(one, states) {
  const fields = [
    { name: 'state', options: states, labels: Object.fromEntries(states.map((state) => [state, t(`flaw_${state}`)])), value: one.state },
    { name: 'inCharge', value: one.person ?? '', optional: true },
  ]
  const values = await ask(`${t('moveFlaw')} · ${one.id}`, t('moveFlaw'), fields, `${one.name} · ${one.agent}\n${t('moveFlawHelp')}`)
  const isSame = !values || (values.state === one.state && values.inCharge === (one.person ?? ''))
  if (!isSame) await moveFlaw(one, values.state, values.inCharge)
}

async function changeVariable(host, action, done, after = 'variableRestart') {
  toast('running', t('sent'), action.split(' ').slice(0, 3).join(' '))
  try {
    const job = await settle(host, action)
    if (job?.state === 'succeeded') toast('succeeded', t(done), t(after))
    else if (job?.state === AWAITING) toast('running', t(AWAITING), t('variableWaits'))
    else toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
    await load()
    return job?.state === 'succeeded'
  } catch (error) {
    toast('failed', t('refused'), explain(error))
    return false
  }
}

// The value leaves this page sealed for the host, and is not kept here.
const endFields = (end) => [
  { name: 'variableUntil', type: 'date', optional: true, value: end?.until ?? '' },
  { name: 'variableEvery', type: 'number', optional: true, value: end?.every ?? '' },
]
const endOf = (values) => facts.endText({ until: values.variableUntil, every: values.variableEvery }, Date.now() / 1000)
const NO_END = 'never never'

// The end of the value before does not hold for the next one: it is asked again.
async function setVariable({ agent, key, application, name, isDated, end }) {
  const fields = [...(name ? [] : [{ name: 'variableName' }]), { name: 'variableValue', type: 'password', optional: true }, ...(isDated ? endFields({ every: end?.every }) : [])]
  const title = `${t(name ? 'replaceVariable' : 'addVariable')} · ${name ?? application}`
  const values = await ask(title, t('saveVariable'), fields, `${application} · ${agent}\n${t('variableHelp')}`)
  if (!values) return
  const wanted = name ?? values.variableName
  if (!isVariable(wanted)) return toast('failed', t('refused'), t('badVariable'))
  if (!isValue(values.variableValue)) return toast('failed', t('refused'), t('badValue'))
  const bound = isDated ? endOf(values) : NO_END
  if (!bound) return toast('failed', t('refused'), t('badEnd'))
  try {
    const sealed = await seal(key, application, wanted, values.variableValue)
    const isSet = await changeVariable(agent, `set ${application} ${wanted} ${sealed}`, 'variableSet')
    if (bound === NO_END && !end?.every) return
    if (isSet) await changeVariable(agent, `until ${application} ${wanted} ${bound}`, 'endNoted', 'endNotedHelp')
    else toast('running', t('variableEnd'), t('endLater'))
  } catch {
    toast('failed', t('refused'), t('notSealed'))
  }
}

const WEBHOOK = /^https?:\/\/[^\s"'\\`<>{}|^]+$/
const COLLECTOR_TOKEN = /^[\w.~+/=:-]*$/

const CHANNELS = ['channelWebhook', 'channelTelegram', 'channelMail']
const BOT_TOKEN = /^\d+:[\w-]{20,}$/
const CHAT = /^(-?\d{1,20}|@\w{5,32})$/

// What each destination asks for, and the address the host recognises it by.
const CHANNEL_FORMS = {
  channelWebhook: {
    fields: () => [{ name: 'channelAddress', type: 'password' }],
    address: ({ channelAddress }) => (WEBHOOK.test(channelAddress.trim()) ? channelAddress.trim() : null),
  },
  channelTelegram: {
    fields: () => [{ name: 'botToken', type: 'password' }, { name: 'chatId' }],
    address: ({ botToken, chatId }) => (BOT_TOKEN.test(botToken.trim()) && CHAT.test(chatId.trim()) ? `https://api.telegram.org/bot${botToken.trim()}/sendMessage?chat_id=${chatId.trim()}` : null),
  },
  channelMail: {
    fields: (relays) => [{ name: 'mailTo' }, { name: 'relayGroup', options: relays, isRaw: true }],
    address: ({ mailTo, relayGroup }) => (ADDRESS.test(mailTo.trim()) ? `mailto:${mailTo.trim()}?relay=${relayGroup}` : null),
  },
}

async function setChannel({ agent, key, application, name, relays = [] }) {
  const title = `${t('alertChannel')} · ${agent}`
  const chosen = await ask(title, t('next'), [{ name: 'channelKind', options: CHANNELS }])
  if (!chosen) return
  const kind = chosen.channelKind
  if (kind === 'channelMail' && !relays.length) return toast('failed', t('refused'), t('noRelay'))
  const form = CHANNEL_FORMS[kind]
  const values = await ask(`${title} · ${t(kind)}`, t('saveVariable'), form.fields(relays), t(`${kind}Help`))
  if (!values) return
  const address = form.address(values)
  if (!address) return toast('failed', t('refused'), t(kind === 'channelWebhook' ? 'badChannel' : `${kind}Bad`))
  try {
    await changeVariable(agent, `set ${application} ${name} ${await seal(key, application, name, address)}`, 'channelSaved', 'channelHello')
  } catch {
    toast('failed', t('refused'), t('notSealed'))
  }
}

const MODEL_NAME = /^[A-Za-z0-9._:/-]+$/
const MODEL_ADDRESS = /^https?:\/\/[^\s@"'\\]+$/
const MODEL_KEY = /^[\x21-\x7e]*$/
const LANGUAGES_SPOKEN = { fr: 'French', en: 'English', de: 'German', es: 'Spanish', it: 'Italian', pt: 'Portuguese', ja: 'Japanese', ko: 'Korean', zh: 'Chinese', ar: 'Arabic' }

// One sealed value holds it all: taking it away leaves nothing behind.
async function setAssistant({ agent, key, application, name }) {
  const title = `${t('assistant')} · ${agent}`
  const values = await ask(title, t('saveVariable'), [{ name: 'modelAddress', value: 'http://127.0.0.1:11434/v1' }, { name: 'modelName' }, { name: 'modelKey', type: 'password', optional: true }], t('assistantHelp'))
  if (!values) return
  const [address, model, secret] = [values.modelAddress, values.modelName, values.modelKey ?? ''].map((text) => text.trim())
  if (!MODEL_ADDRESS.test(address) || !MODEL_NAME.test(model) || !MODEL_KEY.test(secret)) return toast('failed', t('refused'), t('badAssistant'))
  const language = LANGUAGES_SPOKEN[document.documentElement.lang] ?? LANGUAGES_SPOKEN.en
  const sealed = await seal(key, application, name, [address, model, language, secret || '-'].join(' ')).catch(() => null)
  if (!sealed) return toast('failed', t('refused'), t('notSealed'))
  await changeVariable(agent, `set ${application} ${name} ${sealed}`, 'channelSaved', 'assistantSaved')
}

const SIGNING_BYTES = 32

// The secret is made here and shown once: whoever receives checks the signature with it.
async function setReceiver({ agent, key, application }) {
  const title = `${t('eventReceiver')} · ${agent}`
  const values = await ask(title, t('saveVariable'), [{ name: 'channelAddress', type: 'password' }], t('eventReceiverHelp'))
  if (!values) return
  const address = values.channelAddress.trim()
  if (!WEBHOOK.test(address)) return toast('failed', t('refused'), t('badChannel'))
  const secret = `whsec_${btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(SIGNING_BYTES))))}`
  // The secret first: nothing leaves without it.
  for (const [name, value] of [['SECRET', secret], ['URL', address]]) {
    const sealed = await seal(key, application, name, value).catch(() => null)
    if (!sealed) return toast('failed', t('refused'), t('notSealed'))
    if (!(await changeVariable(agent, `set ${application} ${name} ${sealed}`, 'channelSaved', 'eventReceiverSaved'))) return
  }
  await ask(title, '', [], [t('eventSecretOnce'), secret, t('eventSecretUse')].join('\n\n'))
}

const resend = ({ agent, id }) => orderRollout(agent, `resend ${id}`, 'events')

async function setDrain({ agent, key, application }, words) {
  const fields = [{ name: 'collectorAddress', type: 'password' }, { name: 'collectorToken', type: 'password', optional: true }]
  const values = await ask(`${t(words)} · ${agent}`, t('saveVariable'), fields, t(`${words}Help`))
  if (!values) return
  const given = { TOKEN: values.collectorToken.trim(), URL: values.collectorAddress.trim() }
  if (!WEBHOOK.test(given.URL) || !COLLECTOR_TOKEN.test(given.TOKEN)) return toast('failed', t('refused'), t('badCollector'))
  // The token first: nothing leaves without it.
  for (const [name, value] of Object.entries(given).filter(([, value]) => value)) {
    const sealed = await seal(key, application, name, value).catch(() => null)
    if (!sealed) return toast('failed', t('refused'), t('notSealed'))
    if (!(await changeVariable(agent, `set ${application} ${name} ${sealed}`, 'channelSaved', `${words}Saved`))) return
  }
}

// The file is read here, shown without its values, and leaves sealed: all of it
// is taken by the host, or nothing.
async function importVariables({ agent, key, application, variables }) {
  const given = await ask(`${t('importVariables')} · ${application}`, t('preview'), [{ name: 'envFile', type: 'file', optional: true }, { name: 'envText', type: 'area' }], t('importHelp'))
  if (!given) return
  const { entries, left, problems, isTooLarge } = readDotenv(given.envFile ? await given.envFile.text() : given.envText, variables)
  const title = `${t('importVariables')} · ${application}`
  if (problems.length) {
    const lines = problems.map(({ line, name, reason }) => `${t('line')} ${line}${name ? ` · ${name}` : ''} — ${t(reason)}`)
    await ask(title, '', [], `${t('importRefused')}\n${lines.join('\n')}`)
    return
  }
  if (!entries.length) return toast('failed', t('refused'), t('importEmpty'))
  if (isTooLarge) return toast('failed', t('refused'), t('importTooLarge'))
  const preview = [
    ...entries.map(({ name, value, isNew }) => `${name} — ${t(isNew ? 'isAdded' : 'isReplaced')}${value ? '' : ` (${t('isEmpty')})`}`),
    ...left.map((name) => `${name} — ${t('isLeft')}`),
  ]
  if (!(await ask(title, t('importVariables'), [], `${application} · ${agent}\n${preview.join('\n')}\n${t('variableRestart')}`))) return
  try {
    const names = entries.map((entry) => entry.name).join(',')
    const sealed = await seal(key, application, names, entries.map((entry) => entry.value).join('\n'))
    await changeVariable(agent, `import ${application} ${names} ${sealed}`, 'variablesImported')
  } catch {
    toast('failed', t('refused'), t('notSealed'))
  }
}

const ADDRESS = /^[\w.+-]{1,64}@(?=.{1,190}$)[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+$/
const RELAY_HOST = /^[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*$/
const MOST_PORT = 65535

// One relay, described once: each application that takes the group sends through it.
async function setRelay({ agent, key, application }) {
  const fields = [{ name: 'relayHost' }, { name: 'relayPort', type: 'number', value: '587' }, { name: 'relaySecure', options: ['starttls', 'tls'], value: 'starttls', isRaw: true }, { name: 'relayFrom' }, { name: 'relayUser', optional: true }, { name: 'relayPassword', type: 'password', optional: true }]
  const values = await ask(`${t('mailRelay')} · ${application}`, t('saveVariable'), fields, `${application} · ${agent}\n${t('mailRelayHelp')}`)
  if (!values) return
  const [host, port, from] = [values.relayHost, values.relayPort, values.relayFrom].map((text) => String(text).trim())
  if (!RELAY_HOST.test(host) || !(Number(port) >= 1 && Number(port) <= MOST_PORT) || !ADDRESS.test(from)) return toast('failed', t('refused'), t('badRelay'))
  const given = { SMTP_HOST: host, SMTP_PORT: port, SMTP_SECURE: values.relaySecure, SMTP_FROM: from, SMTP_USER: values.relayUser.trim(), SMTP_PASSWORD: values.relayPassword }
  const entries = Object.entries(given).filter(([, value]) => value)
  if (!entries.every(([, value]) => isValue(value))) return toast('failed', t('refused'), t('badValue'))
  const names = entries.map(([name]) => name).join(',')
  const sealed = await seal(key, application, names, entries.map(([, value]) => value).join('\n')).catch(() => null)
  if (!sealed) return toast('failed', t('refused'), t('notSealed'))
  await changeVariable(agent, `import ${application} ${names} ${sealed}`, 'mailRelaySaved')
}

// The access is made and written on the host: nothing of it passes here.
async function giveFiles({ agent, application }) {
  const values = await ask(`${t('filesGive')} · ${application}`, t('filesGive'), [], `${application} · ${agent}\n${t('filesGiveHelp')}`)
  if (!values) return
  await changeVariable(agent, `files ${application}`, 'filesGiven', 'filesGivenHelp')
}

async function tryRelay({ agent, application }) {
  const values = await ask(`${t('mailTry')} · ${application}`, t('mailTry'), [{ name: 'mailTo' }], `${application} · ${agent}\n${t('mailTryHelp')}`)
  if (!values) return
  const to = values.mailTo.trim()
  if (!ADDRESS.test(to)) return toast('failed', t('refused'), t('badMail'))
  await changeVariable(agent, `mail ${application} ${to}`, 'mailTaken', 'mailTakenHelp')
}

async function newGroup(agents) {
  const values = await ask(t('newGroup'), t('newGroup'), [{ name: 'name' }, { name: 'agent', options: agents, value: agents[0] }], t('groupsNote'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  await send(values.agent, `create group ${values.name}`)
}

async function watchAddress(agents) {
  const values = await ask(t('watchNew'), t('watchNew'), [{ name: 'name' }, { name: 'watchAddress' }, { name: 'agent', options: agents, value: agents[0] }], t('watchHelp'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  if (!facts.isCalled(values.watchAddress)) return toast('failed', t('refused'), t('badWatch'))
  await send(values.agent, `create watch ${values.name} ${values.watchAddress}`)
}

async function followUnit(agents, known = '') {
  const values = await ask(t('unitNew'), t('unitNew'), [{ name: 'name', value: facts.nameFrom(known) }, { name: 'unitName', value: known }, { name: 'agent', options: agents, value: agents[0] }], t('unitHelp'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  const unit = values.unitName.trim().replace(/\.service$/, '')
  if (!facts.isUnit(unit)) return toast('failed', t('refused'), t('badUnit'))
  await send(values.agent, `create unit ${values.name} ${unit}`)
}

// The key is drawn here and shown once: the host only ever has its public half.
async function drawTunnelKey() {
  const pair = await crypto.subtle.generateKey({ name: 'X25519' }, true, ['deriveBits'])
  const inText = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes)))
  const secret = new Uint8Array(await crypto.subtle.exportKey('pkcs8', pair.privateKey)).slice(-32)
  return { secret: inText(secret), key: inText(await crypto.subtle.exportKey('raw', pair.publicKey)) }
}

// Said on both sides: the gateway is told who calls, then the host whom to call.
async function linkHost(gateways, hidden) {
  const values = await ask(t('tunnelLink'), t('tunnelLink'), [
    { name: 'tunnelHidden', options: hidden.map(({ agent }) => agent), isRaw: true, value: hidden[0].agent },
    { name: 'tunnelGateway', options: gateways.map(({ agent }) => agent), isRaw: true, value: gateways[0].agent },
  ], t('tunnelHelp'))
  if (!values) return
  const host = hidden.find(({ agent }) => agent === values.tunnelHidden)
  const gateway = gateways.find(({ agent }) => agent === values.tunnelGateway)
  if (host.agent === gateway.agent) return toast('failed', t('refused'), t('tunnelSame'))
  if (!facts.isName(host.agent)) return toast('failed', t('refused'), t('badName'))
  try {
    const steps = [[gateway.agent, () => `create device ${host.agent} ${host.key}`], [gateway.agent, () => 'declared'], [host.agent, (number) => `create uplink gateway ${gateway.endpoint} ${gateway.key} ${gateway.range.replace(/\d+\/24$/, String(number))}`]]
    let number = null
    for (const [agent, action] of steps) {
      const job = await settle(agent, action(number))
      if (job?.state !== 'succeeded') return toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
      number = facts.declared(job.output).numbered.get(host.agent) ?? number
    }
    toast('succeeded', t('sent'), t('sentHelp'))
  } catch (error) {
    return toast('failed', t('refused'), explain(error))
  }
  await load()
}

// One after the other, and no further than the first that fails.
async function inOrder(steps) {
  try {
    for (const [agent, action] of steps) {
      const job = await settle(agent, action)
      if (job?.state !== 'succeeded') {
        toast('failed', `${agent} · ${t(job?.state ?? 'unconfirmed')}`, job?.output ?? t('noOutput'))
        return false
      }
    }
    toast('succeeded', t('sent'), t('sentHelp'))
    return true
  } catch (error) {
    toast('failed', t('refused'), explain(error))
    return false
  } finally {
    await load()
  }
}

// Each is told of the other. One that is visited through a gateway cannot be called.
async function joinHosts(hosts) {
  const agents = hosts.map(({ agent }) => agent)
  const values = await ask(t('meshJoin'), t('meshJoin'), [{ name: 'meshFirst', options: agents, isRaw: true, value: agents[0] }, { name: 'meshSecond', options: agents, isRaw: true, value: agents[1] }], t('meshJoinHelp'))
  if (!values) return
  const both = [values.meshFirst, values.meshSecond].map((name) => hosts.find(({ agent }) => agent === name))
  if (both[0] === both[1]) return toast('failed', t('refused'), t('meshSame'))
  if (!both.every(({ agent }) => facts.isName(agent))) return toast('failed', t('refused'), t('badName'))
  if (both.every(({ isHidden }) => isHidden)) return toast('failed', t('refused'), t('meshHidden'))
  const taken = hosts.flatMap(({ address, peers }) => [address, ...peers.map((peer) => peer.address)]).filter(Boolean)
  const placed = []
  for (const host of both) {
    const address = host.address ?? facts.freeMeshAddress(taken)
    if (!address) return toast('failed', t('refused'), t('meshFull'))
    taken.push(address)
    placed.push({ ...host, address, isNew: !host.address })
  }
  const told = ({ agent, key, address, endpoint, isHidden }) => `peer ${agent} ${key} ${address} ${isHidden ? '-' : endpoint}`
  await inOrder([
    ...placed.filter(({ isNew }) => isNew).map(({ agent, address }) => [agent, `create mesh ${address}`]),
    [placed[0].agent, told(placed[1])],
    [placed[1].agent, told(placed[0])],
  ])
}

async function partHosts(one, other) {
  if (await ask(`${one} ↔ ${other}`, t('meshCut'), [], t('meshCutHelp'))) await inOrder([[one, `part ${other}`], [other, `part ${one}`]])
}

// The port is asked of the host that serves: it alone knows it.
async function offerService(offers, takers) {
  const shown = ({ agent, name }) => `${agent} · ${name}`
  const values = await ask(t('meshOffer'), t('meshOffer'), [
    { name: 'meshService', options: offers.map(shown), isRaw: true, value: shown(offers[0]) },
    { name: 'meshTaker', options: takers.map(shown), isRaw: true, value: shown(takers.find(({ agent }) => offers[0].hosts.includes(agent))) },
    { name: 'variableName', value: 'SERVICE_URL' },
  ], t('meshOfferHelp'))
  if (!values) return
  const offer = offers.find((one) => shown(one) === values.meshService)
  const taker = takers.find((one) => shown(one) === values.meshTaker)
  if (!offer.hosts.includes(taker.agent)) return toast('failed', t('refused'), t('meshUnlinked'))
  if (!isVariable(values.variableName)) return toast('failed', t('refused'), t('badVariable'))
  const servedOn = async () => {
    const { mesh } = facts.declared((await settle(offer.agent, 'declared'))?.output)
    const served = mesh.served.find(({ name }) => name === offer.name)
    return served ? { port: served.port, isGiven: served.hosts.includes(taker.agent) } : null
  }
  try {
    const before = await servedOn()
    if (!before?.isGiven && !(await inOrder([[offer.agent, `serve ${offer.name} ${taker.agent}`]]))) return
    const served = before?.isGiven ? before : await servedOn()
    if (!served) return toast('failed', t('refused'), t('noOutput'))
    await inOrder([[taker.agent, `reach ${taker.name} ${values.variableName} ${offer.name} ${offer.agent} ${served.port}`]])
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  }
}

// What nobody uses any more on a host is no longer lent to it.
async function stopUse(agent, { name, variable, service, host }, isStillUsed) {
  if (!(await ask(`${service} · ${host}`, t('meshStop'), [], t('meshStopHelp')))) return
  await inOrder([[agent, `unreach ${name} ${variable}`], ...(isStillUsed ? [] : [[host, `unserve ${service} ${agent}`]])])
}

async function publishThrough(gateways) {
  const among = gateways.flatMap(({ agent, devices }) => devices.map(({ name }) => `${agent} → ${name}`))
  const values = await ask(t('tunnelPublish'), t('tunnelPublish'), [{ name: 'name' }, { name: 'address' }, { name: 'tunnelBy', options: among, isRaw: true, value: among[0] }, { name: 'tunnelHow', options: ['https', 'http'], isRaw: true, value: 'https' }], t('tunnelPublishHelp'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  const domain = values.address.trim().toLowerCase()
  if (!facts.isDomain(domain)) return toast('failed', t('refused'), t('badAddress'))
  const [agent, device] = values.tunnelBy.split(' → ')
  await send(agent, `create relay ${values.name} ${domain} ${device} ${values.tunnelHow}`)
}

async function newDevice(hosts) {
  const agents = hosts.map(({ agent }) => agent)
  const values = await ask(t('deviceNew'), t('deviceNew'), [{ name: 'name' }, { name: 'agent', options: agents, isRaw: true, value: agents[0] }, { name: 'deviceKey', optional: true }], t('deviceHelp'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  if (values.deviceKey && !facts.isTunnelKey(values.deviceKey)) return toast('failed', t('refused'), t('badDeviceKey'))
  let drawn = { secret: null, key: values.deviceKey }
  try {
    if (!drawn.key) drawn = await drawTunnelKey()
  } catch {
    return toast('failed', t('refused'), t('deviceNoDraw'))
  }
  let number = null
  try {
    const job = await settle(values.agent, `create device ${values.name} ${drawn.key}`)
    if (job?.state !== 'succeeded') return toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
    number = facts.declared((await settle(values.agent, 'declared'))?.output).numbered.get(values.name)
  } catch (error) {
    return toast('failed', t('refused'), explain(error))
  }
  await load()
  const host = hosts.find(({ agent }) => agent === values.agent)
  const address = host.range.replace(/\d+\/24$/, String(number))
  const text = facts.tunnelText({ ...host, address, secret: drawn.secret })
  if (await ask(`${t('deviceNew')} · ${values.name}`, t('download'), [], `${t(drawn.secret ? 'deviceOnce' : 'deviceOwn')}\n\n${text}`)) download(`${values.name}.conf`, text)
}

// Created first as any other image, then the host copies what the former one held.
async function adopt({ agent, item, images }) {
  const values = await ask(`${t('foundAdopt')} · ${item.name}`, t('foundAdopt'), [{ name: 'name', value: facts.freeName(item.name) }], `${item.image} · ${agent}\n${t('foundAdoptHelp')}`)
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  if (values.name === item.name) return toast('failed', t('refused'), t('foundSameName'))
  const actions = [`adopt ${item.engine} ${item.name} ${values.name}`]
  if (!images.includes(values.name)) actions.unshift(['create image', values.name, item.image, item.port, item.folder].filter(Boolean).join(' '))
  try {
    for (const action of actions) {
      const job = await settle(agent, action)
      if (job?.state === AWAITING) return toast('running', t(AWAITING), t('foundAwaiting'))
      if (job?.state !== 'succeeded') return toast('failed', t(job?.state ?? 'unconfirmed'), job?.output ?? t('noOutput'))
    }
    toast('succeeded', t('sent'), t('foundStarted'))
    await load()
  } catch (error) {
    toast('failed', t('refused'), explain(error))
  }
}

const CALLS_EVERY = { every_1h: '1h', every_24h: '24h', every_7d: '7d', every_31d: '31d' }

// The secret is drawn here and shown once: the host only ever has its digest.
async function expectSignal(hosts) {
  const agents = hosts.map(({ agent }) => agent)
  const values = await ask(t('signalNew'), t('signalNew'), [{ name: 'name' }, { name: 'signalEvery', options: Object.keys(CALLS_EVERY), value: 'every_24h' }, { name: 'agent', options: agents, value: agents[0] }], t('signalHelp'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  const secret = inHex(crypto.getRandomValues(new Uint8Array(HOOK_BYTES)))
  const digest = inHex(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(secret)))
  if (!(await send(values.agent, `create signal ${values.name} ${CALLS_EVERY[values.signalEvery]} ${digest}`))) return
  const { address } = hosts.find(({ agent }) => agent === values.agent)
  const call = `${address}/${values.name}/${secret}`
  await ask(`${t('signalNew')} · ${values.name}`, '', [], `${t('signalOnce')}\n\ncurl -fsS '${call}'\n\n${t('signalFailed')}\n\ncurl -fsS '${call}/failed'`)
}

const SILENT_FOR = { hours_1: 1, hours_4: 4, hours_8: 8, hours_24: 24, hours_168: 168 }
const SILENT_ON = { everyDay: 'mon,tue,wed,thu,fri,sat,sun', workDays: 'mon,tue,wed,thu,fri', weekEnd: 'sat,sun' }
const whatToSilence = (names) => ({ name: 'silenceWhat', options: names, labels: { ...Object.fromEntries(names.map((name) => [name, name])), host: t('wholeHost') }, value: names[0] })

async function silence({ agent, names }) {
  const values = await ask(`${t('silenceOnce')} · ${agent}`, t('silenceOnce'), [whatToSilence(names), { name: 'silenceFor', options: Object.keys(SILENT_FOR), value: 'hours_1' }, { name: 'silenceWhy' }], t('silenceHelp'))
  if (!values) return
  if (!facts.isReason(values.silenceWhy)) return toast('failed', t('refused'), t('badWhy'))
  await keepQuiet(agent, `silence ${values.silenceWhat} ${SILENT_FOR[values.silenceFor]}h ${values.silenceWhy.trim()}`, 'silenced', 'silencedHelp')
}

async function silenceWeekly({ agent, names }) {
  const zone = Intl.DateTimeFormat().resolvedOptions().timeZone
  const values = await ask(`${t('silenceWeekly')} · ${agent}`, t('silenceWeekly'), [whatToSilence(names), { name: 'silenceDays', options: Object.keys(SILENT_ON), value: 'everyDay' }, { name: 'silenceHours', value: '02:00-04:00' }, { name: 'silenceWhy' }], `${t('silenceWeeklyHelp')}\n${zone}`)
  if (!values) return
  const span = values.silenceHours.replace(/\s/g, '')
  if (!facts.isSpan(span)) return toast('failed', t('refused'), t('badSpan'))
  if (!facts.isReason(values.silenceWhy)) return toast('failed', t('refused'), t('badWhy'))
  await keepQuiet(agent, `silence ${values.silenceWhat} ${SILENT_ON[values.silenceDays]} ${span} ${zone} ${values.silenceWhy.trim()}`, 'silenced', 'silencedHelp')
}

const endSilence = ({ agent, name }) => keepQuiet(agent, `unsilence ${name}`, 'silenceOver', 'silenceOverHelp')

async function keepQuiet(agent, action, done, after) {
  if (!(await changeVariable(agent, action, done, after))) return
  await settle(agent, 'silences').catch(() => null)
  await load()
}

async function newPortal(agents) {
  const values = await ask(t('newPortal'), t('newPortal'), [{ name: 'name' }, { name: 'agent', options: agents, value: agents[0] }], t('portalsNote'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  await send(values.agent, `create portal ${values.name}`)
}

async function portalLink(agents) {
  const values = await ask(t('portalLink'), t('portalLink'), [{ name: 'name' }, { name: 'linkAddress' }, { name: 'circles', value: '', optional: true }, { name: 'agent', options: agents, value: agents[0] }], t('portalLinkHelp'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  if (!facts.isCalled(values.linkAddress) || values.linkAddress.startsWith('tcp:')) return toast('failed', t('refused'), t('badLinkAddress'))
  const groups = facts.circles(values.circles)
  if (groups === null) return toast('failed', t('refused'), t('badCircles'))
  const wanted = `create link ${values.name} ${values.linkAddress}`
  await send(values.agent, groups.length ? `${wanted} for ${groups.join(',')}` : wanted)
}

async function newStatusPage(agents) {
  const values = await ask(t('newStatusPage'), t('newStatusPage'), [{ name: 'name' }, { name: 'agent', options: agents, value: agents[0] }], t('statusPagesNote'))
  if (!values) return
  if (!facts.isName(values.name)) return toast('failed', t('refused'), t('badName'))
  await send(values.agent, `create status ${values.name}`)
}

async function announce({ agent, name, applications }) {
  const values = await ask(`${t('announce')} · ${name}`, t('announce'), [{ name: 'service', options: applications, value: applications[0], isRaw: true }], t('announceHelp'))
  if (values) await send(agent, `announce ${name} ${values.service}`)
}

async function takeGroup({ agent, application, groups }) {
  const values = await ask(`${t('takeGroup')} · ${application}`, t('takeGroup'), [{ name: 'group', options: groups, value: groups[0] }], t('takeGroupHelp'))
  if (values) await send(agent, `share ${values.group} ${application}`)
}

async function limitVariable({ agent, application, name, end }) {
  const values = await ask(`${t('variableEnd')} · ${name}`, t('saveVariable'), endFields(end), `${application} · ${agent}\n${t('variableEndHelp')}`)
  if (!values) return
  const bound = endOf(values)
  if (!bound) return toast('failed', t('refused'), t('badEnd'))
  await changeVariable(agent, `until ${application} ${name} ${bound}`, 'endNoted', 'endNotedHelp')
}

async function revokeVariable({ agent, application, name }) {
  if (await ask(`${t('revokeVariable')} · ${name}`, t('revokeVariable'), [], `${application} · ${agent}\n${t('revokeVariableHelp')}`)) await changeVariable(agent, `revoke ${application} ${name}`, 'variableRevoked', 'endNotedHelp')
}

async function unsetVariable({ agent, application, name }) {
  if (await ask(`${t('removeVariable')} · ${name}`, t('removeVariable'), [], `${application} · ${agent}\n${t('removeVariableHelp')}`)) await changeVariable(agent, `unset ${application} ${name}`, 'variableGone')
}

// The one button that creates, with its picture and its key.
function createButton() {
  const node = button('', () => createApp(), 'primary create')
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
  const values = await ask(t('addRule'), t('addRule'), fields, `${t('scopeHelp')} ${t('teamHint')}`)
  if (values) await change('grant', views.ruleBody(values))
}

async function removeRule(rule) {
  const text = `${rule.principal} : ${t(rule.effect)} ${t(rule.verb)} — ${views.scopeText(rule)}`
  if (await ask(t('removeRule'), t('removeRule'), [], text)) await change('ungrant', views.ruleBody(rule))
}

async function addMember() {
  const fields = [{ name: 'organisation' }, { name: 'team' }, { name: 'principal' }]
  const values = await ask(t('addMember'), t('addMember'), fields, t('memberHelp'))
  if (values) await change('join', { ...values, team: values.team.replace(/^@/, '') })
}

async function removeMember(member) {
  const text = `${member.principal} — ${member.organisation} / ${member.team}. ${t('removeMemberHelp')}`
  if (await ask(t('removeMember'), t('removeMember'), [], text)) await change('leave', member)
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

const drawn = screens({
  t,
  element,
  button,
  when,
  soon,
  act: {
    look: (name) => (LOOKS[name].includes(localStorage.getItem(name)) ? localStorage.getItem(name) : LOOKS[name][0]),
    looks: (name) => LOOKS[name],
    lookLabel: (name, value) => (name === 'theme' ? t(value) : document.querySelector(`#prefs [data-${name}='${value}']`).textContent),
    prefer: (name, value) => {
      prefer(name, value)
      render()
    },
    languages: () => [...document.querySelectorAll('#prefs [data-language]')].map((one) => [one.dataset.language, one.textContent]),
    language: () => language,
    speak,
    query: () => query,
    matches: (texts) => views.matches(texts.filter((text) => text !== null && text !== undefined), query),
    search: (input) => {
      query = input.value
      const at = input.selectionStart
      render()
      const next = $('screen').querySelector('input[type=search]')
      next?.focus()
      next?.setSelectionRange(at, at)
    },
    go: (address) => (location.hash = address),
    isMeasuring: () => isMeasuring,
    measure,
    read: readNow,
    readBuild: watchBuild,
    watched: () => watched,
    save: download,
    change: changeService,
    route: changeRoute,
    port: changePort,
    limit: changeLimit,
    join: requireSignin,
    maintain: closeService,
    proxy: changeProxy,
    allowKey,
    sleep: changeSleep,
    attach: attachDatabase,
    borrow: borrowVariables,
    clone: cloneApp,
    mount: mountFiles,
    addHook,
    linkForge,
    changeExplained,
    trustForge,
    recipe: changeRecipe,
    header: addHeader,
    movePath, cachePath, path: answerPath, connectShare, scrape, welcome, ruleMeasure, showFigure, newBoard, importBoard, removeBoard, newPanel, movePanel, removePanel, readBoard,
    stages: changeStages,
    advance: advanceRollout,
    abandon: abandonRollout,
    pages: changePages,
    drop: dropRelease,
    images: changeImages,
    steer: steerBuild,
    freeze: freezeBuilds,
    restoreData,
    decideRestore,
    lend: lendDatabase,
    point: pointAddress,
    unpoint: unpointAddress,
    prepareSystem,
    applySystem,
    returnSystem,
    restartHost,
    keepGeneration,
    releaseGeneration,
    runScript,
    stopScript,
    turnScript,
    recall: recallDatabase,
    fill: fillDatabase,
    thaw: thawBuilds,
    publish: publishNow,
    promote: promotePreview,
    publishTogether,
    label: labelService,
    together: () => together,
    copies: changeCopies,
    refresh: refreshPage,
    schedule: scheduleTask,
    around: chooseAround,
    goBack,
    redirect: redirectAddress,
    refuse: refuseVisitor,
    decide: decideFlaw,
    reopen: reopenFlaw,
    moveFlaw,
    followFlaw,
    setVariable,
    setChannel,
    setDrain,
    setReceiver,
    resend,
    importVariables,
    unsetVariable,
    limitVariable,
    revokeVariable,
    setAssistant,
    newGroup,
    setRelay,
    tryRelay,
    giveFiles,
    newStatusPage,
    newPortal,
    silence,
    silenceWeekly,
    endSilence,
    portalLink,
    watchAddress,
    expectSignal,
    followUnit,
    adopt,
    newDevice,
    linkHost,
    joinHosts,
    partHosts,
    offerService,
    stopUse,
    publishThrough,
    announce,
    takeGroup,
    create: createApp,
    createFromRecipe,
    detail,
    place,
    namePlace,
    nameService,
    revoke,
  },
})

// Without a controller, deployments come from a report file and keep their table.
const isDrawn = (name) => Object.hasOwn(drawn, name) && name !== 'measureButton' && (call || name !== 'deployments')

function compose() {
  environments(data.agents)
  const agents = data.agents.filter((agent) => !environment || agent.place?.environment === environment)
  const names = new Set(agents.map((agent) => agent.agent))
  const jobs = environment ? data.jobs.filter((job) => names.has(job.agent)) : data.jobs
  const tiles = environment ? [] : data.services
  const rows = facts.titled(facts.services({ agents, jobs, readings: data.readings, tiles }), data.named)
  return { ...data, agents, jobs, tiles, rows, projects: facts.projects({ agents, rows, tiles, named: data.named }), changes: facts.changes(jobs, data.audit), samples, principal }
}

function renderScreen() {
  if (data === null) {
    $('screen').replaceChildren(element('p', problem ? '' : t('loading'), 'muted'))
    return
  }
  const facing = compose()
  $('count-projects').textContent = String(facing.projects.length)
  $('count-services').textContent = String(facing.rows.length)
  $('screen').replaceChildren(...drawn[page](facing, params))
}

// What a page lets one do, next to its title.
function lead() {
  if (!call || page === 'service') return []
  if (!isDrawn(page)) return [...PAGES[page].toolbar(), button(t('refresh'), load)]
  const creates = ['home', 'projects', 'services', 'deployments', 'data']
  const measures = ['services', 'nixos', 'network', 'observability', 'security', 'catalogue', 'backupsPage', 'secrets', 'automation', 'integrations']
  return [
    ...(page === 'machines' ? [button(t('place'), () => place()), button(t('enrol'), enrol, 'primary')] : []),
    ...(measures.includes(page) ? [drawn.measureButton()] : []),
    ...(creates.includes(page) ? [createButton()] : []),
  ]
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

// A service that crashed is restarted from its alert, where the host allows it.
async function offerRestarts(list, jobs) {
  const latest = facts.latestReadings(jobs)
  for (const alert of list) {
    const id = latest.get(facts.readingKey(alert.agent, 'capabilities'))
    if (id === undefined) continue
    if (!outputs.has(id)) outputs.set(id, (await call('job', { id })).output ?? '')
    alert.isManaged = facts.capabilities(outputs.get(id)).managed.includes(alert.unit)
  }
}

const restartOf = ({ unit, agent }) => button(t('restart'), () => changeService({ name: unit, agent }, `restart ${unit}`, 'restart'), 'primary')

async function attention() {
  const [agents, jobs] = await Promise.all([call('agents'), call('jobs')])
  known = agents
  const list = views.alerts(agents, jobs, seen())
  ring(list.length)
  await offerRestarts(list.filter((alert) => alert.unit), jobs)
  return list
}

// The menu names a subject; its tabs are the pages. A name ending in "*" is
// announced and not built yet.
const GROUPS = {
  infrastructure: ['machines', 'nixos', 'network', 'data', 'secrets', 'backupsPage'],
  operations: ['observability', 'boards', 'security', 'logs', 'jobs', 'alerts', 'automation'],
  administration: ['rights', 'teams', 'audit', 'mcp', 'integrations', 'settings'],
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
  for (const fold of document.querySelectorAll('[data-fold]')) if (fold.dataset.fold === group) fold.open = true
  document.title = `${page === 'service' ? params[1] : t(page)} · Nidril`
}

const PAGES = {
  alerts: {
    columns: ['level', 'event', 'target', 'commands'],
    toolbar: () => [button(t('acknowledgeAll'), () => acknowledge((data ?? []).map((alert) => alert.id)), 'primary')],
    texts: (a) => [t(a.event), a.resource, t(a.level)],
    stats: () => [],
    row: (alert) => [
      cell(badge(alert.level)),
      element('th', t(alert.event)),
      element('td', alert.resource),
      cell(...(alert.isManaged ? [restartOf(alert)] : []), ...(alert.job ? [button(t('detail'), () => detail(alert.job))] : []), button(t('acknowledge'), () => acknowledge([alert.id]))),
    ],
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
  teams: {
    call: 'members',
    columns: ['team', 'organisation', 'principal', 'commands'],
    toolbar: () => [button(t('addMember'), addMember, 'primary')],
    texts: (m) => [m.team, m.organisation, m.principal],
    stats: (list) => [[t('teams'), new Set(list.map((m) => `${m.organisation}/${m.team}`)).size]],
    row: (member) => [
      cell(element('code', `@${member.team}`)),
      element('td', member.organisation),
      element('td', member.principal),
      cell(button(t('removeMember'), () => removeMember(member), 'danger')),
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
    if (link.dataset.page === (page === 'service' ? 'services' : page)) link.setAttribute('aria-current', 'page')
    else link.removeAttribute('aria-current')
  }
  tabs()
  const isService = page === 'service'
  $('title').textContent = isService ? (params[1] ?? '') : t(page)
  document.querySelector('.heading').hidden = isService
  $('crumb').textContent = isService ? (params[1] ?? '') : t(page)
  $('lead').replaceChildren(...lead())
  if (page === 'alerts') environments(known)
  $('environment').parentElement.hidden = (!isDrawn(page) && page !== 'alerts') || $('environment').options.length < 2
  $('subtitle').textContent = isService ? '' : t(`${page}Help`)
  $('who').textContent = principal
  $('avatar').textContent = principal.slice(0, 2).toUpperCase()
  $('profile').hidden = !principal
  $('new').hidden = !call
  $('controller').textContent = t(isReachable ? 'controllerOnline' : 'controllerOff')
  $('controller').parentElement.classList.toggle('off-line', !isReachable)
  $('controller').parentElement.hidden = !call
  $('pill').hidden = !call || page !== 'home'
  $('pill').lastElementChild.textContent = t(isReachable ? 'controllerOnline' : 'controllerOff')
  $('pill').classList.toggle('off-line', !isReachable)
  $('main').dataset.page = page
  $('notice').textContent = problem || (sample ? t('sample') : '')
  $('notice').hidden = isDrawn(page) ? !problem && !sample : !sample
  $('screen').hidden = !isDrawn(page)
  $('table').hidden = isDrawn(page)
  $('stats').hidden = isDrawn(page)
  if (isDrawn(page)) {
    renderScreen()
    return
  }
  const view = PAGES[page]
  const all = (data ?? []).filter((item) => page !== 'alerts' || !environment || item.environment === environment)
  const shown = all.filter((item) => views.matches(view.texts(item), $('search').value))
  $('caption').textContent = t(page)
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
      ;[...tr.cells].forEach((one, index) => (one.dataset.label = t(view.columns[index])))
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

async function gather(wanted) {
  const [agents, jobs, services, audit, health] = await Promise.all(['agents', 'jobs', 'services', 'audit', 'health'].map((name) => call(name)))
  const latest = [...facts.latestReadings(jobs)]
  const unread = latest.filter(([, id]) => !outputs.has(id))
  for (let from = 0; from < unread.length; from += ASKED_TOGETHER) {
    const group = unread.slice(from, from + ASKED_TOGETHER)
    const answers = await Promise.all(group.map(([, id]) => call('job', { id })))
    answers.forEach((answer, index) => outputs.set(group[index][1], answer.output ?? ''))
  }
  const readings = new Map(latest.map(([key, id]) => [key, { id, output: outputs.get(id) }]))
  const rules = wanted === 'service' ? await call('rules') : []
  const boards = wanted === 'boards' ? await call('boards') : []
  const flaws = ['service', 'security'].includes(wanted) ? await call('flaws') : []
  const named = ['home', 'projects', 'services', 'service'].includes(wanted) ? await call('projects') : []
  // Only the sample has a release history: the controller does not collect it yet.
  const releases = sample ? deployments(await (await fetch('sample.json')).json()) : null
  const now = Date.now()
  if (now - (samples.at(-1)?.at ?? 0) >= REFRESH / 2) samples.push(facts.sample(agents, now))
  if (samples.length > SAMPLES_KEPT) samples.shift()
  return { agents, jobs, services, audit, health, readings, rules, boards, flaws, named, releases }
}

async function read(wanted) {
  if (wanted === 'deployments' && !call) {
    const answer = await fetch('report.json', { cache: 'no-store' })
    if (!answer.ok) throw Object.assign(new Error(), { status: answer.status })
    return deployments(await answer.json())
  }
  if (!call) throw Object.assign(new Error(), { status: 401 })
  if (!principal) principal = (await call('me')).principal
  if (wanted === 'alerts') return attention()
  if (isDrawn(wanted)) return gather(wanted)
  return call(PAGES[wanted].call)
}

async function load() {
  const wanted = page
  try {
    const answer = await read(wanted)
    if (wanted !== page) return
    data = answer
    problem = ''
    isReachable = true
  } catch (error) {
    if (wanted !== page) return
    data = isDrawn(wanted) ? null : []
    problem = explain(error)
    isReachable = Boolean(error.status) && error.status < 500
  }
  render()
}

function words(address) {
  try {
    return address.split('/').map((part) => decodeURIComponent(part))
  } catch {
    return ['home']
  }
}

function route() {
  const [wanted, ...rest] = words(location.hash.slice(1))
  const next = Object.hasOwn(PAGES, wanted) || isDrawn(wanted) ? wanted : 'home'
  const isSamePage = next === page && data !== null
  page = next
  params = rest
  query = ''
  problem = ''
  $('search').value = ''
  if (!isSamePage) {
    data = null
    window.scrollTo(0, 0)
  }
  render()
  load()
}

$('search').addEventListener('input', render)
$('environment').addEventListener('change', (event) => {
  environment = event.target.value
  render()
})
for (const choice of document.querySelectorAll('[data-language]')) choice.addEventListener('click', () => speak(choice.dataset.language))
$('new').addEventListener('click', () => createApp())

let chosen = 0

// Every entry runs what its button runs, so the rights are the same.
function entries() {
  const pages = [...new Set([...Object.keys(drawn), ...Object.keys(PAGES)])].filter((name) => !['measureButton', 'service'].includes(name)).map((name) => ({ label: t(name), run: () => (location.hash = name) }))
  const actions = call ? [['place', () => place()], ['enrol', enrol], ['create', () => createApp()], ['measure', measure], ['newJob', submit], ['addRule', addRule], ['refresh', load]] : []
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
    choice.addEventListener('click', () => {
      prefer(name, choice.dataset[name])
      render()
    })
$('dialog-cancel').addEventListener('click', () => $('dialog').close())
document.addEventListener('keydown', (event) => {
  const wanted = opens(event, event.target.tagName, $('dialog').open || $('palette').open || $('wizard').open)
  if (wanted) {
    event.preventDefault()
    if (wanted === 'prefs') $('prefs').togglePopover()
    else if (wanted === 'alerts') location.hash = 'alerts'
    else if (wanted === 'create') createApp()
    else openPalette()
  }
  if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
    event.preventDefault()
    const field = isDrawn(page) ? $('screen').querySelector('input[type=search]') : $('search')
    if (field) field.focus()
    else openPalette()
  }
})
window.addEventListener('hashchange', route)
// Not while a dialog is open or a control in the table has the focus.
setInterval(() => {
  const busy = $('dialog').open || $('wizard').open || isMeasuring || $('rows').contains(document.activeElement) || $('screen').contains(document.activeElement)
  if (!document.hidden && !busy && call && !sample && (isDrawn(page) || ['alerts', 'jobs'].includes(page))) load()
  else if (!busy && !document.hidden && call) attention().catch(() => ring(0))
}, REFRESH)

Object.keys(LOOKS).forEach((name) => look(name))
route()
if (call) attention().catch(() => ring(0))
