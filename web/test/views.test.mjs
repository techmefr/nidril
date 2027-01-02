import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { test } from 'node:test'
import { SERVICE_TABS, screens } from '../screens.mjs'
import { client, takeToken } from '../api.mjs'
import { demo } from '../demo.mjs'
import { messages } from '../i18n.mjs'
import { actionText, fromHex, jobCommands, matches, memoryUsed, projects, ruleBody, scopeText, serviceTiles, toHex, usage, VERBS, KINDS } from '../views.mjs'
import { alerts, board } from '../views.mjs'

test('only a job that has not ended can be cancelled, only a doubtful one settled', () => {
  assert.deepEqual(jobCommands('queued'), ['cancel'])
  assert.deepEqual(jobCommands('unknown'), ['applied', 'notApplied'])
  for (const state of ['succeeded', 'failed', 'cancelled']) assert.deepEqual(jobCommands(state), [])
})

test('the forms say exactly what the API expects', () => {
  assert.equal(actionText({ kind: 'diagnose', application: 'x', revision: '' }), 'diagnose')
  assert.equal(actionText({ kind: 'status', application: 'blog' }), 'status blog')
  assert.equal(actionText({ kind: 'rollback', application: 'blog', revision: 'abc' }), 'rollback blog abc')
  assert.deepEqual(ruleBody({ principal: 'bob', project: '', host: null }), { principal: 'bob' })
  assert.equal(scopeText({ organisation: 'home', host: 'web' }), 'home / * / * / web / *')
})

test('certificates survive the trip through hexadecimal', () => {
  const bytes = Uint8Array.from([0, 15, 16, 255])
  assert.deepEqual(fromHex(toHex(bytes)), bytes)
  assert.throws(() => fromHex('zz'))
  assert.throws(() => fromHex('abc'))
})

test('a missing figure is not shown as zero', () => {
  assert.equal(memoryUsed({ memory_kb: '100', memory_free_kb: '25' }), 75)
  assert.equal(memoryUsed({}), null)
  assert.ok(matches(['web-1', undefined], ' WEB '))
  assert.ok(!matches(['web-1'], 'db'))
})

test('the token leaves the address bar and travels in a header only', async () => {
  const kept = new Map()
  const storage = { setItem: (k, v) => kept.set(k, v), getItem: (k) => kept.get(k) ?? null }
  let address = ''
  const history = { replaceState: (_, __, url) => (address = url) }
  assert.equal(takeToken({ hash: '#token=ab12', pathname: '/' }, history, storage), 'ab12')
  assert.equal(address, '/#home')
  assert.equal(takeToken({ hash: '#jobs', pathname: '/' }, history, storage), 'ab12')

  let sent
  const fetch = async (url, options) => {
    sent = { url, options }
    return { ok: false, status: 403 }
  }
  await assert.rejects(client('ab12', fetch)('jobs'), { status: 403 })
  assert.equal(sent.url, '/api/jobs')
  assert.equal(sent.options.headers['X-Nidril-Token'], 'ab12')
  const full = async () => ({ ok: false, status: 409, json: async () => ({ error: 'over the quota of home/site, limited to 1' }) })
  await assert.rejects(client('ab12', full)('submit'), { status: 409, reason: 'over the quota of home/site, limited to 1' })
})

test('the sample shows every screen and changes nothing', async () => {
  for (const name of ['me', 'agents', 'jobs', 'rules', 'members', 'audit', 'services']) assert.ok(await demo(name))
  await assert.rejects(demo('revoke'), { status: 403 })
})

test('every word the screens use exists in both languages', () => {
  assert.deepEqual(Object.keys(messages.en), Object.keys(messages.fr))
  for (const [language, words] of Object.entries(messages)) {
    assert.deepEqual(Object.keys(words).sort(), Object.keys(messages.fr).sort(), language)
    for (const [word, text] of Object.entries(words)) assert.equal(text.includes('{n}'), messages.fr[word].includes('{n}'), `${language} ${word}`)
  }
  const read = (name) => readFileSync(new URL(`../${name}`, import.meta.url), 'utf8')
  const source = ['app.mjs', 'screens.mjs', 'wizard.mjs'].map(read).join('\n')
  const marked = [...read('index.html').matchAll(/data-i18n(?:-label)?="([^"]+)"/g)].map((match) => match[1])
  const words = [...source.matchAll(/\bt\('([A-Za-z0-9_-]+)'\)/g)].map((match) => match[1])
  for (const word of [...words, ...marked, ...SERVICE_TABS, ...VERBS, ...KINDS, 'approveHelp']) assert.ok(word in messages.fr, word)
})

test('the console uses every call of the API', () => {
  const api = JSON.parse(readFileSync(new URL('../../crates/nidril-net/openapi.json', import.meta.url), 'utf8'))
  const app = readFileSync(new URL('../app.mjs', import.meta.url), 'utf8')
  const gathered = /Promise\.all\(\[([^\]]*)\]\.map\(\(name\) => call\(name\)/.exec(app)[1]
  const used = new Set([...`${gathered}`.matchAll(/'(\w+)'/g), ...app.matchAll(/(?:\bcall\(|\bchange\(|call: )'(\w+)'/g)].map(([, name]) => name))
  const calls = Object.keys(api.paths).map((path) => path.replace('/api/', ''))
  assert.deepEqual(calls.filter((name) => !used.has(name)), ['schema'])
})

test('the console serves every page file', () => {
  const served = readFileSync(new URL('../../crates/nidril-net/src/console.rs', import.meta.url), 'utf8')
  const files = readdirSync(new URL('..', import.meta.url)).filter((name) => /\.(mjs|css|html)$/.test(name))
  const icons = readdirSync(new URL('../icons', import.meta.url)).filter((name) => name.endsWith('.svg')).map((name) => `icons/${name}`)
  for (const name of [...files, ...icons]) assert.ok(served.includes(`page!("${name}"`), name)
})

test('every drawn screen has a name and a sentence in every language', () => {
  const nothing = () => null
  const { measureButton, service, ...drawn } = screens({ t: nothing, element: nothing, button: nothing, when: nothing, soon: nothing, act: {} })
  assert.ok(measureButton && service)
  for (const name of Object.keys(drawn)) for (const words of Object.values(messages)) assert.ok(words[name] && words[`${name}Help`], name)
})

test('the sample tells its flaws and its projects as the controller does', async () => {
  const api = JSON.parse(readFileSync(new URL('../../crates/nidril-net/openapi.json', import.meta.url), 'utf8'))
  const { required } = api.components.schemas.Flaw
  for (const one of await demo('flaws')) assert.deepEqual(Object.keys(one).sort(), [...required].sort(), one.flaw)
  const { required: told } = api.components.schemas.Project
  for (const one of await demo('projects')) assert.deepEqual(Object.keys(one).sort(), [...told].sort(), one.service)
})

test('the sample answers what the drawn screens ask', async () => {
  for (const name of ['agents', 'jobs', 'services', 'audit', 'health', 'rules', 'boards', 'flaws', 'projects']) assert.ok(await demo(name), name)
  const read = async (id) => (await demo('job', { id })).output
  assert.match(await read(8), /changes=.*create/)
  assert.match(await read(12), /ActiveState=active/)
})

test('only web addresses become tiles', () => {
  const tiles = serviceTiles([
    { name: 'blog', url: 'https://blog.example/admin' },
    { name: 'bad', url: 'javascript:alert(1)' },
    { url: 'https://nameless.example' },
  ])
  assert.deepEqual(tiles, [{ name: 'blog', url: 'https://blog.example/admin', address: 'blog.example' }])
  assert.deepEqual(serviceTiles({}), [])
})

test('services are grouped by project, the unnamed ones last', () => {
  const tiles = serviceTiles([
    { name: 'notes', url: 'https://notes.example' },
    { name: 'shop', url: 'https://shop.example', project: 'Shop' },
  ])
  assert.deepEqual(
    projects(tiles).map((group) => [group.name, group.services.length]),
    [
      ['Shop', 1],
      [null, 1],
    ],
  )
})

test('usage averages only the machines that answer', () => {
  const machine = (online, free) => ({ online, inventory: { memory_kb: '100', memory_free_kb: free, disk_free_percent: '40' } })
  assert.deepEqual(usage([machine(true, '50'), machine(true, '30'), machine(false, '0')]), { memory: 60, disk: 60 })
  assert.deepEqual(usage([]), { memory: null, disk: null })
})

test('services are started, stopped and restarted from the console, and a waiting job approved', () => {
  for (const kind of ['start', 'stop', 'restart', 'logs', 'inspect']) assert.equal(actionText({ kind, application: 'nginx' }), `${kind} nginx`)
  assert.equal(actionText({ kind: 'ports', application: '' }), 'ports')
  assert.deepEqual(jobCommands('awaiting_approval'), ['approve', 'cancel'])
})

test('alerts come from offline machines, full disks and jobs that wait', async () => {
  const { alerts } = await import('../views.mjs')
  const agents = [
    { agent: 'a', online: false, seen_at: 5, inventory: {}, place: { environment: 'production' } },
    { agent: 'b', online: true, seen_at: 9, inventory: { disk_free_percent: '4' } },
  ]
  const jobs = [{ id: 1, agent: 'b', state: 'unknown' }, { id: 2, agent: 'b', state: 'succeeded' }]
  const all = alerts(agents, jobs)
  assert.deepEqual(all.map((alert) => alert.id), ['offline:a:5', 'disk:b', 'job:1:unknown'])
  assert.equal(all[0].environment, 'production')
  assert.deepEqual(alerts(agents, jobs, ['offline:a:5', 'disk:b', 'job:1:unknown']), [])
})

test('the board puts what is broken first', async () => {
  const { board } = await import('../views.mjs')
  const rows = board({
    agents: [{ agent: 'a', online: true, inventory: { failed_units: 'postgresql' } }],
    jobs: [{ id: 1, agent: 'a', action: 'rollback blog abcdefabcdef', state: 'succeeded' }],
    releases: [
      { application: 'shop', kind: 'rollback', revision: '1234567890', state: 'succeeded', at: 2 },
      { application: 'shop', kind: 'deploy', revision: 'ffffffffff', state: 'failed', at: 1 },
    ],
    tiles: [{ name: 'files', address: 'files.example', url: 'https://files.example' }],
  })
  assert.deepEqual(rows.map((row) => [row.name, row.level]), [
    ['postgresql', 'bad'],
    ['shop', 'warn'],
    ['blog', 'warn'],
    ['files', 'unknown'],
    ['a', 'ok'],
  ])
  assert.equal(rows[1].version, '1234567')
})

test('the alert of a crashed service names what to restart, and where', () => {
  const agents = [{ agent: 'a', online: true, inventory: { failed_units: 'nidril-app-shop+nginx' } }]
  assert.deepEqual(alerts(agents, []).map(({ unit, agent }) => [unit, agent]), [['nidril-app-shop', 'a'], ['nginx', 'a']])
  assert.equal(alerts([{ agent: 'a', online: false }], [])[0].unit, undefined)
})

test('a host that must reboot is marked, and no longer shown as fine', () => {
  const agents = [{ agent: 'a', online: true, inventory: { reboot: 'required' } }, { agent: 'b', online: true, inventory: { reboot: 'no' } }]
  assert.deepEqual(alerts(agents, []).map((a) => [a.event, a.resource]), [['alertReboot', 'a']])
  const rows = board({ agents, jobs: [], releases: [], tiles: [] })
  assert.deepEqual(rows.map((r) => [r.name, r.level, r.event]), [['a', 'warn', 'alertReboot'], ['b', 'ok', 'boardOnline']])
})

test('a creation is said in the words of the executor', async () => {
  const { creationText } = await import('../views.mjs')
  const values = { name: 'blog', source: 'https://forge.example/me/blog', branch: '', database: 'yes', cache: 'no' }
  assert.equal(creationText({ ...values, kind: 'site' }), 'create site blog https://forge.example/me/blog main')
  assert.equal(creationText({ ...values, kind: 'node' }), 'create node blog https://forge.example/me/blog main database')
  assert.equal(creationText({ ...values, kind: 'node', unrouted: 'yes' }), 'together blog + create node blog https://forge.example/me/blog main database + unroute blog')
  assert.equal(creationText({ ...values, kind: 'site', unrouted: 'yes' }), 'create site blog https://forge.example/me/blog main')
  assert.equal(creationText({ ...values, kind: 'node', unrouted: 'no' }), creationText({ ...values, kind: 'node' }))
  assert.equal(creationText({ ...values, kind: 'database' }), 'create database blog')
  assert.equal(creationText({ ...values, kind: 'database', engine: 'postgresql' }), 'create database blog')
  assert.equal(creationText({ ...values, kind: 'database', engine: 'mariadb' }), 'create database blog mariadb')
  assert.equal(creationText({ ...values, kind: 'dockerfile', innerPort: '3000', dataPath: '' }), 'create dockerfile blog https://forge.example/me/blog main 3000')
  assert.equal(creationText({ ...values, kind: 'dockerfile', innerPort: '80', dataPath: '/data' }), 'create dockerfile blog https://forge.example/me/blog main 80 /data')
  const image = { kind: 'image', name: 'wiki', imageName: 'me/wiki:2', innerPort: '3000' }
  assert.equal(creationText({ ...image, dataPath: '' }), 'create image wiki docker.io/me/wiki:2 3000')
  assert.equal(creationText({ ...image, imageName: 'nginx:1.27', dataPath: '/data' }), 'create image wiki docker.io/library/nginx:1.27 3000 /data')
})
