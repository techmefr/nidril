import assert from 'node:assert/strict'
import { test } from 'node:test'
import * as facts from '../facts.mjs'

const mockAgent = (more = {}) => ({
  agent: 'web-1',
  online: true,
  inventory: { cpus: '4', load: '1.00', memory_kb: '100', memory_free_kb: '40', failed_units: 'none' },
  place: { organisation: 'home', project: 'blog', environment: 'production' },
  ...more,
})
const CAPABILITIES = 'applications=blog\nservices=nginx,nidril-app-shop\nreads=status,logs\nchanges=rollback\nmanaged=nidril-app-shop'
const readings = (entries) => new Map(entries.map(([key, id, output]) => [key, { id, output }]))
const rowsOf = (more) => facts.services({ agents: [mockAgent()], jobs: [], tiles: [], readings: readings([['web-1 capabilities', 1, CAPABILITIES]]), ...more })

test('only the newest successful reading of each kind is kept', () => {
  const job = (id, action, state = 'succeeded') => ({ id, agent: 'web-1', action, state })
  const latest = facts.latestReadings([job(1, 'ports'), job(5, 'ports', 'failed'), job(3, 'ports'), job(4, 'restart nginx')])
  assert.deepEqual([...latest], [['web-1 ports', 3]])
})

test('services come from what the host says it accepts, never from a guess', () => {
  const rows = rowsOf()
  assert.deepEqual(rows.map((row) => [row.name, row.unit, row.managed, row.state]), [
    ['nginx', 'nginx', false, 'unmeasured'],
    ['shop', 'nidril-app-shop', true, 'unmeasured'],
    ['blog', null, false, 'unmeasured'],
  ])
  assert.deepEqual(rowsOf({ readings: new Map() }), [])
})

test('a host is asked for declarations only when it takes them', () => {
  assert.deepEqual(facts.capabilities(CAPABILITIES).changes, ['rollback'])
  assert.deepEqual(facts.capabilities('changes=rollback,create,remove').changes, ['rollback', 'create', 'remove'])
  assert.deepEqual(facts.capabilities(null).changes, [])
})

test('a state is shown only while its measure still holds', () => {
  const measured = [
    ['web-1 capabilities', 1, CAPABILITIES],
    ['web-1 inspect nidril-app-shop', 5, 'ActiveState=active\nNRestarts=2\nMemoryCurrent=1048576'],
    ['web-1 inspect nginx', 6, 'ActiveState=inactive\nMemoryCurrent=[not set]'],
  ]
  const shop = (more) => rowsOf({ readings: readings(measured), ...more }).find((row) => row.name === 'shop')
  assert.deepEqual([shop().state, shop().restarts, shop().memory], ['online', 2, 1048576])
  const restarted = [{ id: 9, agent: 'web-1', action: 'restart nidril-app-shop', state: 'succeeded' }]
  assert.equal(shop({ jobs: restarted }).state, 'unmeasured')
  assert.equal(shop({ agents: [mockAgent({ online: false })] }).state, 'offline')
  const crashed = mockAgent()
  crashed.inventory.failed_units = 'nidril-app-shop+redis'
  assert.equal(shop({ agents: [crashed] }).state, 'failed')
  const nginx = rowsOf({ readings: readings(measured) }).find((row) => row.name === 'nginx')
  assert.deepEqual([nginx.state, nginx.memory], ['stopped', null])
})

test('a declared application is one service, with what was asked at its creation', () => {
  const jobs = [{ id: 2, agent: 'web-1', action: 'create node shop https://forge.example/me/shop main database', state: 'succeeded' }]
  const read = readings([['web-1 capabilities', 1, CAPABILITIES], ['web-1 declared', 3, 'shop node\nstatus=applied']])
  const rows = rowsOf({ jobs, readings: read })
  assert.equal(rows.filter((row) => row.name === 'shop').length, 1)
  const shop = rows.find((row) => row.name === 'shop')
  assert.equal(shop.kind, 'node')
  assert.deepEqual(shop.made, { kind: 'node', source: 'https://forge.example/me/shop', branch: 'main', database: true, cache: false })
  assert.equal(facts.declared('shop node\nstatus=failed: the build').status, 'failed: the build')
  assert.deepEqual(facts.declared('').items, [])
  assert.deepEqual(facts.declared('shop node\nmoved=shop /old /new permanent\nmoved=shop /odd').moved, [{ name: 'shop', from: '/old', to: '/new', isPermanent: true }])
  for (const [from, to] of [['/old', '/new'], ['/docs/*', '/*'], ['/docs/*', '/'], ['/old', 'https://example.org/a']]) assert.ok(facts.isMove(from, to), `${from} ${to}`)
  for (const [from, to] of [['/', '/new'], ['old', '/new'], ['/old', ''], ['/old', '//evil.example'], ['/old', '/new/*'], ['/hooks/git', '/new'], ['/a/../b', '/new'], ['/old', 'http://example.org'], ['/old', '/$host']]) assert.ok(!facts.isMove(from, to), `${from} ${to}`)
  const shown = facts.declared('shop node\nopen status\nbare status\nshown=open shop\nroute=open status.example.org public')
  assert.deepEqual(shown.items.map((item) => item.name), ['shop'])
  assert.deepEqual(shown.statusPages, [{ name: 'open', applications: ['shop'] }, { name: 'bare', applications: [] }])
})

test('projects gather services and links, a link already measured is not shown twice', () => {
  const tiles = [
    { name: 'Shop', url: 'https://shop.example', project: 'blog' },
    { name: 'Files', url: 'https://files.example', project: 'Personal' },
  ]
  const rows = rowsOf({ tiles })
  assert.equal(rows.find((row) => row.name === 'shop').url, 'https://shop.example')
  const list = facts.projects({ agents: [mockAgent(), mockAgent({ agent: 'new', place: null })], rows, tiles })
  assert.deepEqual(list.map((one) => [one.name, one.services.length, one.links.length]), [['blog', 3, 0], ['Personal', 0, 1]])
})

test('changes are dated by the audit, reads are left out', () => {
  const jobs = [
    { id: 1, key: 'a', agent: 'web-1', action: 'create site blog https://forge.example/me/blog main', state: 'succeeded' },
    { id: 2, key: 'b', agent: 'web-1', action: 'inspect nginx', state: 'succeeded' },
    { id: 3, key: 'c', agent: 'web-1', action: 'restart nidril-app-shop', state: 'failed' },
  ]
  const list = facts.changes(jobs, [{ reference: 'a', at: 12 }])
  assert.deepEqual(list.map((one) => [one.verb, one.name, one.at]), [['restart', 'shop', null], ['create', 'blog', 12]])
})

test('a rule is shown on the services it reaches and no other', () => {
  const row = { name: 'shop', unit: 'nidril-app-shop' }
  assert.ok(facts.reaches({ organisation: 'home' }, row, mockAgent()))
  assert.ok(facts.reaches({ organisation: 'home', project: 'blog', resource: 'shop' }, row, mockAgent()))
  assert.ok(!facts.reaches({ organisation: 'home', environment: 'preview' }, row, mockAgent()))
  assert.ok(!facts.reaches({ organisation: 'other' }, row, mockAgent()))
  assert.ok(!facts.reaches({ organisation: 'home' }, row, mockAgent({ place: null })))
})

test('figures that cannot be worked out are missing, not zero', () => {
  assert.equal(facts.loadPercent({ load: '1.00', cpus: '4' }), 25)
  assert.equal(facts.loadPercent({ load: '9', cpus: '2' }), 100)
  assert.equal(facts.loadPercent({ load: '0.5' }), null)
  assert.deepEqual(facts.sample([mockAgent(), mockAgent({ online: false })], 7), { at: 7, load: 25, memory: 60 })
  assert.deepEqual(facts.sample([], 7), { at: 7, load: null, memory: null })
  assert.deepEqual(facts.openPorts('22 one address\n443 all addresses'), [{ port: 22, everywhere: false }, { port: 443, everywhere: true }])
  assert.deepEqual(facts.release('current=abc previous=none'), { current: 'abc', previous: null })
})

test('the assistant stops at the step that is wrong, with the limits of the executor', () => {
  const good = { kind: 'site', source: 'https://forge.example/me/blog', branch: '', name: 'blog', agent: 'web-1' }
  for (const step of [0, 1, 2, 3]) assert.equal(facts.wizardProblem(step, good), null)
  for (const source of ['', 'http://forge.example/me/blog', 'https://forge.example/blog', 'https://me@forge.example/me/blog', 'https://forge.example/../blog'])
    assert.equal(facts.wizardProblem(0, { ...good, source }), 'badSource', source)
  assert.equal(facts.wizardProblem(0, { ...good, branch: '-x' }), 'badBranch')
  assert.equal(facts.wizardProblem(0, { ...good, kind: 'database', source: '' }), null)
  for (const name of ['', 'Blog', '1blog', 'a'.repeat(20)]) assert.equal(facts.wizardProblem(1, { ...good, name }), 'badName', name)
  assert.equal(facts.wizardProblem(2, { ...good, agent: '' }), 'noHost')
})

test('a measure asks only for what the host declared', () => {
  assert.deepEqual(facts.measures('web-1', CAPABILITIES).map((one) => one.action), ['inspect nginx', 'inspect nidril-app-shop', 'status blog'])
  assert.deepEqual(facts.measures('web-1', ''), [])
})

test('an image is asked for in full, with its port and its data', () => {
  const values = { kind: 'image', imageName: 'nginx:1.27', innerPort: '80', dataPath: '' }
  assert.equal(facts.wizardProblem(0, values), null)
  assert.equal(facts.wizardProblem(0, { ...values, imageName: 'ghcr.io/me/app:v2', dataPath: '/var/data' }), null)
  for (const imageName of ['', 'nginx', 'Nginx:1', 'nginx:1;x', 'a/../b:1']) assert.equal(facts.wizardProblem(0, { ...values, imageName }), 'badImage', imageName)
  for (const innerPort of ['0', '65536', 'x', '']) assert.equal(facts.wizardProblem(0, { ...values, innerPort }), 'badPort')
  for (const dataPath of ['/', 'data', '/a/../b', '/a:/b']) assert.equal(facts.wizardProblem(0, { ...values, dataPath }), 'badDataPath')
})

const REPORT = (exposure, ...lines) => ['scanned=1767225600', 'database=2026-01-01', `exposure=${exposure}`, `total=${lines.length}`, ...lines].join('\n')
const CRITICAL = 'CVE-2021-44906 critical 9.8 - minimist 1.2.0 1.2.6'
const EXPLOITED = 'CVE-2023-44487 high 7.5 exploited nghttp2 1.52.0 -'

test('the same flaw is more urgent where anyone can reach it', () => {
  const [flaw] = facts.report(REPORT('public', CRITICAL)).items
  assert.deepEqual(['public', 'unknown', 'private', 'none'].map((exposure) => facts.urgency(flaw, exposure)), ['now', 'now', 'plan', 'plan'])
  assert.deepEqual([flaw.package, flaw.version, flaw.fixed, flaw.isExploited], ['minimist', '1.2.0', '1.2.6', false])
})

test('an exploited flaw of a public application comes before a critical one behind a private network', () => {
  const readings = new Map([
    ['web-1 capabilities', { output: 'scanned=shop,wiki,later' }],
    ['web-1 vulnerabilities shop', { output: REPORT('private', CRITICAL) }],
    ['web-1 vulnerabilities wiki', { output: REPORT('public', 'CVE-1 low 2 - a 1 2', EXPLOITED) }],
  ])
  const { reports, items } = facts.weaknesses([{ agent: 'web-1' }], readings)
  assert.deepEqual(reports.map((one) => [one.name, one.exposure, one.total]), [['shop', 'private', 1], ['wiki', 'public', 2]])
  assert.deepEqual(items.map((one) => [one.name, one.urgency]), [['wiki', 'now'], ['shop', 'plan'], ['wiki', 'watch']])
  assert.equal(items[0].fixed, null)
})

test('a flaw without a fix waits, unless it cannot', () => {
  const read = (exposure) => {
    const readings = new Map([
      ['web-1 capabilities', { output: 'scanned=wiki' }],
      ['web-1 vulnerabilities wiki', { output: REPORT(exposure, 'CVE-1 low 2 - a 1 2', 'CVE-2 high 8 - b 1 -', EXPLOITED) }],
    ])
    return facts.weaknesses([{ agent: 'web-1' }], readings).items.filter(facts.isActionable).map((item) => item.id)
  }
  assert.deepEqual(read('public'), ['CVE-2023-44487', 'CVE-1'])
  assert.deepEqual(read('private'), ['CVE-1'])
  assert.deepEqual(read('unknown'), ['CVE-2023-44487', 'CVE-1'])
  assert.equal(facts.report('scanned=1\ntotal=3\nfixable=2').fixable, 2)
  assert.equal(facts.report('scanned=1\ntotal=3').fixable, null)
  assert.equal(facts.report(REPORT('public', CRITICAL)).isWhole, true)
  assert.equal(facts.report(`scanned=1\ntotal=3\n${CRITICAL}`).isWhole, false)
})

test('a report that says something else is not read as safe', () => {
  assert.equal(facts.report('').exposure, 'unknown')
  assert.equal(facts.report('exposure=constructor').exposure, 'unknown')
  assert.deepEqual(facts.report('total=9\n<img src=x>').items, [])
  assert.equal(facts.report('total=9').total, 9)
})

test('what a model answers never passes for what it was sent, nor for a fact', () => {
  const read = facts.explanation('model=m\nat=5\nplace=remote\n>exposure=public\n<first \n+part\n<place=local\n<>exposure=none')
  assert.deepEqual(read, { model: 'm', at: 5, isLocal: false, sent: ['exposure=public'], answer: ['first part', 'place=local', '>exposure=none'] })
  assert.deepEqual(facts.explanation(null).answer, [])
})

test('a brick is a role and its tool, not a service', () => {
  const { items, bricks } = facts.declared('shop node\nprobes brick gatus\nstatus=applied')
  assert.deepEqual(items.map((item) => item.name), ['shop'])
  assert.equal(bricks.get('probes'), 'gatus')
  assert.equal(facts.declared('').bricks.size, 0)
})

test('a probe that says nothing known is not shown as up', () => {
  const { tool, items } = facts.probes('tool=gatus\nat=1000\nshop up 12 100 60\nwiki unknown - - -\nodd fine 1 1 1', 1060)
  assert.equal(tool, 'gatus')
  assert.deepEqual(items.map((item) => [item.name, item.state, item.latency]), [['shop', 'up', 12], ['wiki', 'unknown', null], ['odd', 'unknown', 1]])
})

test('an old probe, or one without a date, is not taken for the present', () => {
  const told = (output, now) => facts.probes(output, now).items.map((item) => item.state)
  assert.deepEqual(told('at=1000\nshop up 12 100 60\nwiki down 0 35 60', 1180), ['up', 'down'])
  assert.deepEqual(told('at=1000\nshop up 12 100 60\nwiki down 0 35 60', 1181), ['unknown', 'unknown'])
  assert.deepEqual(told('shop up 12 100 60', 1000), ['unknown'])
  assert.equal(facts.probes('at=1000\nshop up 12 100 60', 9999).at, 1000)
})

test('only plain words are looked for in the kept journals', () => {
  assert.equal(facts.searchAction('nginx', '  connection   refused '), 'find nginx connection refused')
  assert.equal(facts.searchAction('nginx', 'GET /a.b'), 'find nginx GET /a.b')
  for (const text of ['', '  ', null, 'a"}', 'a|b', 'é', 'a b c d e f g', 'x'.repeat(65)]) assert.equal(facts.searchAction('nginx', text), null, text)
  assert.equal(facts.capabilities('find=on').canFind, true)
})

test('an application that asks for the sign-in is told, and is not taken for another one', () => {
  const { items, joined } = facts.declared('blog site\nshop node\nroute=blog www.example.org private\njoin=blog\nstatus=applied')
  assert.deepEqual(items.map((item) => item.name), ['blog', 'shop'])
  assert.deepEqual([...joined], ['blog'])
})

test('a blocked address is told with its end, and a silent tool is not taken for a calm one', () => {
  const { tool, isUp, never, watched, items } = facts.blocked('tool=fail2ban\nat=1\nnever=127.0.0.1,::1\nstate=up\nwatch sshd\nblocked 203.0.113.9 sshd 1800\nblocked 2001:db8::7 nidril-web -\nblocked <b> sshd 1\nblocked')
  assert.deepEqual([tool, isUp, never, watched], ['fail2ban', true, ['127.0.0.1', '::1'], ['sshd']])
  assert.deepEqual(items, [{ address: '203.0.113.9', rule: 'sshd', until: 1800 }, { address: '2001:db8::7', rule: 'nidril-web', until: null }])
  assert.equal(facts.blocked('tool=fail2ban\nstate=down').isUp, false)
  assert.equal(facts.blocked(null).tool, null)
})

test('what a visitor may do is told, and is not taken for an application', () => {
  const { items, limits, refused } = facts.declared('blog site\nlimit=blog 60\nrefused=blog 203.0.113.9\nrefused=blog 2001:db8::/32')
  assert.deepEqual(items.map((item) => item.name), ['blog'])
  assert.equal(limits.get('blog'), 60)
  assert.deepEqual(refused, [{ name: 'blog', address: '203.0.113.9' }, { name: 'blog', address: '2001:db8::/32' }])
  assert.deepEqual(['60', '0', '007', '100001', 'x', ''].map(facts.isRate), [true, false, false, false, false, false])
  assert.deepEqual(['203.0.113.9', '203.0.113.0/24', '2001:db8::/32', 'all', '1.2.3.4 5.6.7.8', ''].map(facts.isVisitor), [true, true, true, false, false, false])
})

test('a newer image is told, and one that could not be read is not said to be current', () => {
  const items = facts.updates('at=1\nwiki newer 1700\nnight wiki backup 1800\nshop current -\nmail unknown -\nodd perhaps 1')
  assert.deepEqual(items, [{ name: 'wiki', state: 'newer', since: 1700, night: { end: 'backup', at: 1800 } }, { name: 'shop', state: 'current', since: null, night: null }, { name: 'mail', state: 'unknown', since: null, night: null }])
  assert.deepEqual(facts.updates(null), [])
  assert.deepEqual([...facts.declared('wiki image\nfollow=wiki').followed], ['wiki'])
})

test('an application is never said to be protected by guess', () => {
  const { tool, address, items } = facts.signin('tool=pocket-id\naddress=https://signin.example.org\ngatus signin\nforgejo own\nshop none\nodd maybe')
  assert.deepEqual([tool, address], ['pocket-id', 'https://signin.example.org'])
  assert.deepEqual(items.map((item) => item.join), ['signin', 'own', 'none', 'none'])
  assert.equal(facts.signin('address=javascript:alert(1)').address, null)
  assert.deepEqual(facts.signin(null).items, [])
})

test('a measure that was not taken is not a zero', () => {
  const { tool, at, items } = facts.metrics('tool=prometheus\nat=5\ncpu 12 9 71\nmemory - - -\nodd 1 2 3\ndisk 1 2')
  assert.deepEqual([tool, at], ['prometheus', 5])
  assert.deepEqual(items, [{ name: 'cpu', now: 12, average: 9, most: 71 }, { name: 'memory', now: null, average: null, most: null }])
  const day = [...Array(22).fill('-'), '1.5', '2'].join(',')
  const { loads } = facts.metrics(`load shop 8.4 5 31.7 312 290 418\nload off - 1 2 - 3 4\nload odd 1 2\nhours shop cpu ${day}\nhours shop memory 1,2`)
  assert.deepEqual(loads.map((one) => one.name), ['shop', 'off'])
  assert.deepEqual([loads[0].cpu.now, loads[0].cpu.most, loads[0].memory.now], [8.4, 31.7, 312 * 1024 * 1024])
  assert.deepEqual([loads[0].cpu.hours.length, loads[0].cpu.hours[0], loads[0].cpu.hours[23]], [24, null, 2])
  assert.equal(loads[0].memory.hours, null)
  assert.deepEqual([loads[1].cpu.now, loads[1].memory.now, loads[1].cpu.average], [null, null, 1])
  assert.ok(facts.measures('web-1', 'metrics=on').some((one) => one.action === 'metrics'))
  assert.ok(!facts.measures('web-1', '').some((one) => one.action === 'metrics'))
})

test('requests are counted by application, and a broken count is not shown', () => {
  const hours = Array(24).fill(0).with(23, 4).join(',')
  const output = `at=9\nsince=5\nrecent shop 4 1\nday shop 40 30 2 3 5 9000 120\nhours shop ${hours}\nerrors shop 1,2\nday quiet 0 0 0 0 0 0 -\nday odd 1 2`
  const { at, since, items } = facts.requests(output)
  assert.deepEqual([at, since, items.map((one) => one.name)], [9, 5, ['shop', 'quiet']])
  const [shop, quiet] = items
  assert.deepEqual([shop.total, shop.refused, shop.failed, shop.share, shop.bytes, shop.late], [40, 3, 5, 12.5, 9000, 120])
  assert.deepEqual([shop.hours.at(-1), shop.hours.length, shop.errors], [4, 24, null])
  assert.deepEqual([quiet.total, quiet.share, quiet.late], [0, null, null])
  assert.deepEqual(facts.requests(undefined).items, [])
  assert.ok(facts.measures('web-1', 'requests=on').some((one) => one.action === 'requests'))
  assert.ok(!facts.measures('web-1', '').some((one) => one.action === 'requests'))
})

test('an address is told apart from the applications, and private unless said public', () => {
  const { items, routes, status } = facts.declared('shop node\nwiki image\nroute=shop www.example.org public\nroute=wiki w.example.org\nstatus=applied')
  assert.deepEqual(items.map((item) => item.name), ['shop', 'wiki'])
  assert.deepEqual([...routes], [['shop', { domain: 'www.example.org', isPublic: true }], ['wiki', { domain: 'w.example.org', isPublic: false }]])
  assert.equal(status, 'applied')
})

test('a certificate is judged by the host, and by its end since then', () => {
  const list = facts.certificates('at=1\na.org valid 950400\nb.org valid 10\nc.org untrusted 950400\nd.org absent -\nodd! valid 1\ne.org fine 1', 86400)
  assert.deepEqual(list.map((one) => [one.name, one.state, one.days]), [['a.org', 'valid', 10], ['b.org', 'expired', -1], ['c.org', 'untrusted', 10], ['d.org', 'absent', null]])
  assert.ok(facts.measures('web-1', 'certificates=on').some((one) => one.action === 'certificates'))
  assert.ok(!facts.measures('web-1', '').some((one) => one.action === 'certificates'))
})

test('the score of a host counts only what was read and is good', () => {
  const fine = 'at=1000\npasswords good -\nfirewall good -\nkeys good -\nclear good -\nage good 3\nrestart good -'
  assert.deepEqual(facts.hardening(fine, 1060), { at: 1000, score: 100, left: [] })
  const mixed = facts.hardening('at=1000\npasswords good -\nfirewall unknown -\nkeys good -\nclear bad redis:6379\nage good 3\nrestart bad -', 1060)
  assert.equal(mixed.score, 57)
  assert.deepEqual(mixed.left.map((one) => [one.name, one.state, one.detail]), [['clear', 'bad', 'redis:6379'], ['restart', 'bad', null], ['firewall', 'unknown', null]])
  const seen = facts.hardening('at=1000\npasswords bad sshd\nkeys bad 3:/var/lib/a\nage bad 40', 1060).left.map((one) => one.detail)
  assert.deepEqual(seen.slice(0, 3), [null, '/var/lib/a (+2)', '40'])
  const old = facts.hardening(fine, 1000 + 86401)
  assert.deepEqual([old.score, old.left.every((one) => one.state === 'unknown')], [0, true])
  const cut = facts.hardening('at=1000\npasswords good -\nkeys odd -', 1060)
  assert.deepEqual([cut.score, cut.left.length], [21, 5])
  assert.deepEqual([facts.hardening(undefined, 1), facts.hardening('', 1)], [null, null])
  assert.ok(facts.measures('web-1', 'audit=on').some((one) => one.action === 'audit'))
  assert.ok(!facts.measures('web-1', '').some((one) => one.action === 'audit'))
})

test('the firewall says who opened a port, and which ones may still be opened', () => {
  const wall = facts.firewall('enabled=yes\nopenable=80,443,5432\ntcp 22 host\ntcp 80 console\nudp 5000-5010 host\ntcp 5432 host wg0\ntrusted wg1\nodd 1 host')
  assert.equal(wall.isEnabled, true)
  assert.deepEqual(wall.rules.map((rule) => [rule.protocol, rule.port, rule.isFromConsole, rule.network]), [['tcp', '22', false, null], ['tcp', '80', true, null], ['udp', '5000-5010', false, null], ['tcp', '5432', false, 'wg0']])
  assert.deepEqual([wall.trusted, wall.closed], [['wg1'], ['443', '5432']])
  assert.equal(facts.firewall('enabled=no\nopenable=').isEnabled, false)
  assert.deepEqual(facts.firewall(undefined), { isEnabled: null, rules: [], trusted: [], closed: [] })
})

test('what a group gives is told with its origin, and its own variable hides it', () => {
  const output = 'key=k\ngroup company\nset company A\nset company B\nset company C\ngroup staging\nset staging B\napp shop\nfrom shop company\nfrom shop staging\nset shop C\nvault shop\napp wiki\napart wiki'
  const [company, , shop, wiki] = facts.variables({ id: 1, output }, 'web', []).applications
  assert.ok(company.isGroup && !shop.isGroup)
  assert.ok(shop.isKept && !wiki.isKept && !company.isKept)
  assert.deepEqual(shop.groups, ['company', 'staging'])
  assert.deepEqual(shop.inherited, [{ name: 'A', group: 'company' }, { name: 'B', group: 'staging' }])
  assert.ok(wiki.isApart && wiki.inherited.length === 0)
  assert.deepEqual(facts.declared('shop node\ncompany group\nshare=shop company').items.map((item) => item.name), ['shop'])
})

test('what another store gives is told with its name, and whether it was read', () => {
  const output = 'key=k\napp shop\nset shop A\noutside shop team vault failed\ngiven shop B\napp wiki\noutside wiki other infisical read'
  const [shop, wiki] = facts.variables({ id: 1, output }, 'web', []).applications
  assert.deepEqual(shop.outside, { store: 'team', tool: 'vault', isRead: false, names: ['B'] })
  assert.deepEqual(shop.variables, ['A'])
  assert.deepEqual(wiki.outside, { store: 'other', tool: 'infisical', isRead: true, names: [] })
})

test('the end of a variable is told, and another value clears it', () => {
  const now = Date.parse('2027-01-10T12:00:00Z') / 1000
  const line = (name, rest) => `set shop ${name}\nends shop ${name} ${rest}\n`
  const output = `key=k\ndates=on\napp shop\napp shop@previews\n${line('OLD', '2027-01-09 never 2026-01-01 ended')}${line('SOON', '2027-01-10 90 2026-12-01 good')}${line('FAR', '2027-01-18 never 2026-12-01 good')}${line('DUE', 'never 30 2026-12-11 good')}${line('GONE', 'never never 2026-12-01 revoked')}set shop PLAIN`
  const read = (...actions) => facts.variables({ id: 1, output }, 'web', actions.map((action, at) => ({ id: at + 2, agent: 'web', action, state: 'succeeded' })), now).applications
  const states = (shop) => Object.fromEntries(Object.entries(shop.ends).map(([name, end]) => [name, end.state]))
  const [shop, previews] = read()
  assert.deepEqual(states(shop), { DUE: 'due', FAR: 'good', GONE: 'revoked', OLD: 'ended', SOON: 'ending' })
  assert.deepEqual([shop.isDated, previews.isDated], [true, false])
  const [after] = read('set shop OLD …', 'import shop GONE,SOON …', 'revoke shop PLAIN', 'until shop PLAIN 2027-03-01 never', 'until shop FAR never never')
  assert.deepEqual(states(after), { DUE: 'due', PLAIN: 'revoked', SOON: 'good' })
  assert.deepEqual([after.ends.SOON.until, after.ends.SOON.since], [null, '2027-01-10'])
})

test('an end is asked with a day to come and a right number of days', () => {
  const now = Date.parse('2027-01-10T12:00:00Z') / 1000
  const said = (until, every) => facts.endText({ until, every }, now)
  assert.deepEqual([said('', ''), said('2027-01-10', ''), said('', '90'), said('2027-02-01', '3650')], ['never never', '2027-01-10 never', 'never 90', '2027-02-01 3650'])
  for (const wrong of [['2027-01-09', ''], ['soon', ''], ['', '0'], ['', '1.5'], ['', '3651'], ['', 'x']]) assert.equal(said(...wrong), null)
})

test('names of variables are those of the host, then what changed since', () => {
  const alone = { ends: {}, isDated: false, isGroup: false, isApart: false, isKept: false, built: null, groups: [], inherited: [], lent: [], outside: null }
  const reading = { id: 5, output: 'key=abc-_\napp shop\nset shop A\nset shop B\napp wiki' }
  const job = (id, action, state = 'succeeded', agent = 'web') => ({ id, agent, action, state })
  const jobs = [job(9, 'unset shop C'), job(8, 'set shop C …'), job(7, 'unset shop A'), job(6, 'set wiki D …'), job(4, 'set shop OLD …'), job(10, 'set shop E …', 'failed'), job(11, 'set shop F …', 'succeeded', 'other')]
  assert.deepEqual(facts.variables(reading, 'web', jobs), { key: 'abc-_', applications: [{ name: 'shop', variables: ['B'], ...alone }, { name: 'wiki', variables: ['D'], ...alone }] })
  assert.equal(facts.variables(undefined, 'web', jobs), null)
})

test('a backup is healthy only when it is readable, recent and did not fail', () => {
  const text = (values) => ['last=100000', 'failed=-', 'storage=ok', 'place=here', 'size=5', 'copies=2', 'trial=ok 100100 3', 'database shop', 'files wiki', 'odd thing', ...values].join('\n')
  const state = (values, now = 100200) => facts.backups(text(values), now)
  assert.equal(state([]).problem, null)
  assert.deepEqual(state([]).trial, { isGood: true, end: 'ok', at: 100100 })
  assert.deepEqual(state([]).kept, [{ kind: 'database', name: 'shop' }, { kind: 'files', name: 'wiki' }])
  assert.equal(state(['storage=unreadable']).problem, 'unreadable')
  assert.equal(state(['failed=100150']).problem, 'failed')
  assert.equal(state(['last=-']).problem, 'never')
  assert.equal(state([], 100000 + 27 * 3600).problem, 'late')
  assert.equal(state(['goal shop 24 missed']).problem, 'late')
  assert.equal(state(['trial=never']).trial, null)
  assert.equal(state(['trial=database 100100 3']).trial.isGood, false)
  const told = state(['restorable shop', 'restorable wiki', 'copy 1a2b3c4d 90000', 'copy 5e6f7a8b 100000', 'copy ../x 5', 'aside wiki 100150', 'restore wiki 1a2b3c4d done 100150'])
  assert.deepEqual(told.restorable, [{ name: 'shop', asideSince: null }, { name: 'wiki', asideSince: 100150 }])
  assert.deepEqual(told.known.map((one) => one.id), ['5e6f7a8b', '1a2b3c4d'])
  assert.deepEqual(told.asked, { name: 'wiki', what: '1a2b3c4d', state: 'done', at: 100150 })
  assert.equal(state(['restore wiki 1a2b3c4d odd 1']).asked, null)
  assert.deepEqual(state([]).restorable, [])
  assert.equal(facts.backups('', 1), null)
  assert.equal(facts.backups('last=1', 2).problem, 'unreadable')
})

test('only a full plain name is an address', () => {
  for (const good of ['example.org', 'a.b-c.example.org', 'xn--bcher-kva.example']) assert.ok(facts.isDomain(good), good)
  for (const bad of ['', 'example', 'Example.org', '10.0.0.1', '*.example.org', '-a.example.org', 'a..org', 'a.org;', 'a.org b', `${'a'.repeat(64)}.org`]) assert.ok(!facts.isDomain(bad), bad)
})

test('a Dockerfile needs a repository, a port, and an acceptable folder', () => {
  const values = { kind: 'dockerfile', source: 'https://forge.example/me/shop', branch: 'main', innerPort: '3000', dataPath: '' }
  assert.equal(facts.wizardProblem(0, values), null)
  assert.equal(facts.wizardProblem(0, { ...values, source: 'http://forge.example/me/shop' }), 'badSource')
  assert.equal(facts.wizardProblem(0, { ...values, innerPort: '' }), 'badPort')
  assert.equal(facts.wizardProblem(0, { ...values, dataPath: '/a:/b' }), 'badDataPath')
})

test('a preview goes online by the commit and the digest it holds, or says why not', () => {
  const [commit, digest] = ['a'.repeat(40), 'b'.repeat(64)]
  const heldOf = (line) => facts.previews(`shop feat-x https://feat-x--shop.example.org\n${line}`).map((one) => one.held)
  assert.deepEqual(heldOf(`version shop feat-x ${commit} ${digest} ready`), [{ commit, digest, fitness: 'ready' }])
  assert.deepEqual(heldOf(`version shop feat-x ${commit} ${digest} variables`), [{ commit, digest, fitness: 'variables' }])
  for (const wrong of [`version shop feat-x ${commit} ${commit} ready`, `version shop feat-x main ${digest} ready`, `version shop feat-x ${commit} ${digest} maybe`, `version blog feat-x ${commit} ${digest} ready`]) assert.deepEqual(heldOf(wrong), [null])
  const [made] = facts.changes([{ id: 1, agent: 'web-1', action: `promote shop feat-x ${commit} ${digest}`, state: 'succeeded', key: 'k' }], [])
  assert.deepEqual([made.verb, made.name], ['promote', 'shop'])
})

test('a declared container is one service that can be updated', () => {
  const jobs = [{ id: 2, agent: 'web-1', action: 'create image wiki docker.io/me/wiki:2 3000 /data', state: 'succeeded' }]
  const can = 'services=podman-wiki\nmanaged=podman-wiki\nchanges=rollback,create,update,remove'
  const [wiki, ...others] = rowsOf({ jobs, readings: readings([['web-1 capabilities', 1, can], ['web-1 declared', 3, 'wiki image']]) })
  assert.deepEqual(others, [])
  assert.deepEqual([wiki.name, wiki.unit, wiki.kind, wiki.declared, wiki.made.image], ['wiki', 'podman-wiki', 'image', true, 'docker.io/me/wiki:2'])
  assert.equal(facts.changes([{ id: 4, agent: 'web-1', action: 'update wiki', state: 'queued', key: 'k' }], [])[0].name, 'wiki')
})

test('a branch shown beside an application is told with its address, and nothing else is a link', () => {
  const shown = facts.previews('shop feat-x https://feat-x--shop.example.org\nshop odd javascript:alert(1)\nshop more https://a.example.org/x\nbroken')
  assert.deepEqual(shown, [{ name: 'shop', branch: 'feat-x', url: 'https://feat-x--shop.example.org', held: null }])
  assert.deepEqual([...facts.declared('shop node\npreviews=shop').previewed], ['shop'])
  assert.deepEqual(facts.previews(null), [])
})

test('a task that never ran is not said to have succeeded', () => {
  assert.deepEqual(facts.lastRun('ActiveState=inactive\nResult=success\nExecMainExitTimestamp='), { state: 'neverRun', at: null })
  assert.deepEqual(facts.lastRun('ActiveState=inactive\nResult=success\nExecMainExitTimestamp=@1700'), { state: 'succeeded', at: 1700 })
  assert.deepEqual(facts.lastRun('ActiveState=failed\nResult=exit-code\nExecMainExitTimestamp=@1700'), { state: 'failed', at: 1700 })
  assert.equal(facts.lastRun('ActiveState=activating\nResult=success').state, 'running')
  assert.equal(facts.lastRun(undefined).state, 'unmeasured')
  assert.deepEqual(facts.declared('shop node\nschedule=shop clean daily\nschedule=shop odd often').schedules, [{ name: 'shop', script: 'clean', pace: 'daily', isSuspended: false }])
  assert.deepEqual(['node', 'dockerfile', 'compose', 'image', undefined].map(facts.hasTasks), [true, true, false, false, false])
  assert.equal(facts.isScript('clean-up') && !facts.isScript('Clean') && !facts.isScript('a b') && !facts.isScript('--x'), true)
})

const readingsWith = (decided, id = 9, exposure = 'public') =>
  new Map([
    ['web-1 capabilities', { id: 1, output: 'scanned=shop\ndecisions=on' }],
    ['web-1 vulnerabilities shop', { id: 5, output: REPORT(exposure, CRITICAL) }],
    ['web-1 decisions', { id, output: decided }],
  ])
const FLAW = CRITICAL.split(' ')[0]

test('a flaw set aside leaves the list until its date, and comes back with the reason', () => {
  const read = (line, id) => facts.weaknesses([{ agent: 'web-1' }], readingsWith(line, id), 100)
  const held = read(`shop ${FLAW} accepted unused 200 held`)
  assert.deepEqual([held.items.length, held.aside.map((one) => [one.agent, one.id, one.kind])], [0, [['web-1', FLAW, 'accepted']]])
  for (const [line, back] of [[`shop ${FLAW} postponed planned 90 held`, 'ended'], [`shop ${FLAW} accepted protected 200 exposed`, 'exposed'], [`shop ${FLAW} accepted nofix 200 fixable`, 'fixable']]) {
    const { items, aside } = read(line)
    assert.deepEqual([items.length, items[0].decision.back, aside.length], [1, back, 0])
  }
})

test('a decision that is older than the report, damaged or about something else hides nothing', () => {
  const read = (line, id) => facts.weaknesses([{ agent: 'web-1' }], readingsWith(line, id), 100).items.length
  assert.equal(read(`shop ${FLAW} accepted unused 200 held`, 4), 1)
  for (const line of ['', `wiki ${FLAW} accepted unused 200 held`, `shop ${FLAW} accepted unused x held`, `shop ${FLAW} accepted whatever 200 held`, `shop ${FLAW} accepted unused 200 strange`, `shop ${FLAW} accepted unused 200`])
    assert.equal(read(line), 1, line)
})

test('a choice becomes the one action the host knows', () => {
  const given = { application: 'shop', flaw: FLAW, reason: 'planned' }
  assert.deepEqual(facts.choices.map((choice) => facts.decisionAction({ ...given, choice })), [`postpone shop ${FLAW} 7 planned`, `postpone shop ${FLAW} 30 planned`, `postpone shop ${FLAW} 90 planned`, `accept shop ${FLAW} planned`])
  assert.equal(facts.reasonsFor(true).includes('nofix'), false)
  assert.equal(facts.reasonsFor(false).includes('nofix'), true)
})

test('steps are numbers that grow up to everyone', () => {
  assert.equal(facts.stepsOf('10, 50, 100'), '10,50,100')
  assert.equal(facts.stepsOf('5 % 100 %'), '5,100')
  for (const bad of ['', '100', '10, 50', '50, 10, 100', '10, 10, 100', '0, 100', '-5, 100', 'ten, 100', '1.5, 100', '10, 100, 200', '1,2,3,4,5,6,7,8,9,10,100']) assert.equal(facts.stepsOf(bad), null, bad)
})

test('a rollout tells both versions, and is unknown once its publisher is silent', () => {
  const [release, previous] = ['c'.repeat(40), 'b'.repeat(40)]
  const open = `shop state=open release=${release} previous=${previous} share=10 then=50 since=900 held=errors live=20,0,12,80 next=3,1,15,90 steps=10,50,100 minutes=60 at=1000`
  const [shop, wiki, api] = facts.rollouts(`${open}\nwiki state=idle steps=10,100 minutes=none at=1000\napi state=unread`, 1100)
  assert.deepEqual(shop, {
    name: 'shop', state: 'open', release, previous, share: 10, then: 50, since: 900, minutes: 60, held: 'errors',
    live: { requests: 20, errors: 0, median: 12, slowest: 80 },
    next: { requests: 3, errors: 1, median: 15, slowest: 90 },
  })
  assert.equal(wiki.state, 'idle')
  assert.equal(wiki.minutes, null)
  assert.equal(api.state, 'unread')
  assert.equal(facts.rollouts(open, 2000)[0].state, 'unread')
  assert.equal(facts.rollouts(open.replace(release, 'x'), 1100)[0].state, 'unread')
  assert.deepEqual(facts.rollouts('', 1100), [])
})

test('the steps of an application are read where it is declared, and its rollout when the host has one', () => {
  const { staged, items } = facts.declared('shop node\nstages=shop 10,50,100 by-hand\nstatus=applied')
  assert.deepEqual([...staged], [['shop', { steps: '10,50,100', pace: 'by-hand' }]])
  assert.equal(items.length, 1)
  const asked = facts.measures('web-1', 'applications=\nservices=\nstages=on').map((one) => one.action)
  assert.deepEqual(asked, ['stages'])
  assert.ok(!facts.measures('web-1', 'applications=\nservices=').some((one) => one.action === 'stages'))
})

test('reading the previews or the rollouts of a host is not a change', () => {
  const job = (id, action) => ({ id, agent: 'web-1', action, state: 'succeeded' })
  const made = facts.changes([job(1, 'previews'), job(2, 'stages'), job(3, 'previews shop on'), job(4, 'stages shop 10,100 by-hand')], [])
  assert.deepEqual(made.map((one) => one.id).sort(), [3, 4])
})

test('the release kept for its pages is told while its publisher speaks', () => {
  const release = 'a'.repeat(40)
  const line = `shop state=kept release=${release} until=4600 health=good minutes=60 at=1000`
  const [shop, wiki, api] = facts.keptPages(`${line}\nwiki state=idle minutes=60 at=1000\napi state=unread`, 1100)
  assert.deepEqual(shop, { name: 'shop', state: 'kept', release, until: 4600, isGood: true })
  assert.deepEqual([wiki.state, api.state], ['idle', 'unread'])
  assert.equal(facts.keptPages(line.replace('good', 'silent'), 1100)[0].isGood, false)
  assert.equal(facts.keptPages(line, 2000)[0].state, 'unread')
  assert.equal(facts.keptPages(line.replace(release, 'x'), 1100)[0].state, 'unread')
  const { kept, items } = facts.declared('shop node\npages=shop 30\nstatus=applied')
  assert.deepEqual([...kept], [['shop', '30']])
  assert.equal(items.length, 1)
  assert.deepEqual(facts.measures('web-1', 'applications=\nservices=\npages=on').map((one) => one.action), ['pages'])
})

test('only whole widths, qualities and names of sites are sent', () => {
  assert.equal(facts.imageSizes('640, 1200', '75', ''), '640,1200 75')
  assert.equal(facts.imageSizes('640 640', '75;90', 'https://Images.example.com/, cdn.example.com'), '640 75,90 images.example.com cdn.example.com')
  for (const [widths, qualities, origins] of [['', '75', ''], ['15', '75', ''], ['3841', '75', ''], ['640', '0', ''], ['640', '101', ''], ['640', '1,2,3,4,5,6', ''], ['6.5', '75', ''], ['640', '75', 'localhost'], ['640', '75', '127.0.0.1'], ['640', '75', 'http://a.example.com'], ['640', '75', 'a.example.com/path']]) {
    assert.equal(facts.imageSizes(widths, qualities, origins), null, `${widths} ${qualities} ${origins}`)
  }
  const { resized, items } = facts.declared('shop node\nimages=shop 640,1200 75 images.example.com\nimages=blog 640 75\nstatus=applied')
  assert.deepEqual(resized.get('shop'), { widths: '640,1200', qualities: '75', origins: ['images.example.com'] })
  assert.deepEqual(resized.get('blog').origins, [])
  assert.equal(items.length, 1)
})

test('copies of pages are asked for and told as the host sees them', () => {
  assert.equal(facts.pagePaths('/, /blog/ /blog;/docs/v1.2'), '/ /blog /docs/v1.2')
  for (const wrong of ['', 'blog', '/a/../b', '/a//b', '/a;b c', '/a%2fb', '/hooks', '/oauth2/x', '/_nidril/image', Array.from({ length: 21 }, (_, at) => `/${at}`).join(' ')]) assert.equal(facts.pagePaths(wrong), null, wrong)
  for (const right of ['/', '/blog', '/blog/a?b=1']) assert.ok(facts.isAskedPage(right, ['/', '/blog']), right)
  for (const wrong of ['/blogger', '/other', 'blog', '/blog/a b', '/blog#a']) assert.ok(!facts.isAskedPage(wrong, ['/', '/blog']), wrong)
  const line = 'shop state=failing seconds=600 made=84 failing=1 at=1000 page=/blog/a status=502 since=900'
  const [shop, api] = facts.pageCopies(`${line}\napi state=unread`, 1100)
  assert.deepEqual(shop, { name: 'shop', state: 'failing', made: 84, failed: { page: '/blog/a', status: '502', since: 900, count: 1 } })
  assert.deepEqual(api, { name: 'api', state: 'unread', made: null, failed: null })
  assert.equal(facts.pageCopies(line, 5000)[0].state, 'unread')
  const { copied, items } = facts.declared('shop node\ncopies=shop 600 / /blog\nstatus=applied')
  assert.deepEqual(copied.get('shop'), { seconds: '600', paths: ['/', '/blog'] })
  assert.equal(items.length, 1)
  assert.deepEqual(facts.measures('web-1', 'applications=\nservices=\ncopies=on').map((one) => one.action), ['copies'])
})

test('publications are read with the time they took, and a wrong line is left out', () => {
  const output = `4 running live - 100 110 -\n3 failed feat-x ${'a'.repeat(40)} 50 52 60\n2 succeeded live ${'b'.repeat(40)} 10 12 42\n1 queued live - 5 - -\nx running live - 1 2 3\n9 odd live - 1 2 3`
  const list = facts.builds(output, 130)
  assert.deepEqual(list.map(({ id, seconds }) => [id, seconds]), [[4, 20], [3, 8], [2, 30], [1, null]])
  assert.deepEqual([list[0].commit, list[0].preview, list[1].preview], [null, null, 'feat-x'])
  assert.equal(facts.usualTime(list), 30)
  assert.equal(facts.usualTime([]), null)
  assert.deepEqual(facts.builds(undefined, 1), [])
  assert.ok(facts.measures('web', 'applications=\nservices=\nbuilds=shop').some(({ action }) => action === 'builds shop'))
})

test('the speed seen by visitors is graded, and a day without visits stays unknown', () => {
  const [shop, quiet] = facts.speeds('at=1\nweek shop 12 2600 180 300\ndays shop -,-,3000,2500,-,2400,2600\nweek quiet 0 - - -\ndays quiet -,-')
  assert.deepEqual([shop.visits, shop.main, shop.days.filter((day) => day === null).length], [12, 2600, 3])
  assert.deepEqual(['main', 'gesture', 'moved'].map((kind) => facts.speedGrade(kind, shop[kind])), ['fair', 'good', 'poor'])
  assert.deepEqual([quiet.visits, quiet.main, quiet.days, facts.speedGrade('main', null)], [0, null, null, null])
  assert.deepEqual(facts.speeds(undefined), [])
  assert.ok(facts.measures('web', 'speed=on').some(({ action }) => action === 'speed'))
  assert.ok(facts.declared('shop node\nmeasured=shop').measured.has('shop'))
})

test('the other addresses of an application are read with what they lead to', () => {
  const { redirects } = facts.declared('shop node\nblog site\nredirect=shop www.example.org\nredirect=shop example.com')
  assert.deepEqual(redirects, [{ name: 'shop', address: 'www.example.org' }, { name: 'shop', address: 'example.com' }])
  assert.deepEqual(facts.declared('shop node').redirects, [])
})

test('a freeze is told with its reason until it ends, and a reason is a few words', () => {
  const output = 'frozen 200 sales week\n41 failed live - 1 2 3'
  assert.deepEqual(facts.freeze(output, 100), { until: 200, reason: 'sales week' })
  assert.equal(facts.freeze(output, 200), null)
  assert.equal(facts.freeze('41 failed live - 1 2 3', 100), null)
  assert.equal(facts.freeze(undefined, 100), null)
  assert.equal(facts.builds(output, 100).length, 1)
  assert.equal(facts.fewWords('  semaine  des soldes '), 'semaine des soldes')
  for (const wrong of ['', '  ', 'a'.repeat(33), 'a '.repeat(25)]) assert.equal(facts.fewWords(wrong), null)
})

test('an application under maintenance is told, with its words or none', () => {
  const { closed } = facts.declared('blog site\nmaintenance=blog back at 6 pm\nmaintenance=wiki')
  assert.deepEqual([...closed], [['blog', 'back at 6 pm'], ['wiki', '']])
  assert.equal(facts.declared('blog site').closed.size, 0)
})

test('the task before the releases of an application is told', () => {
  assert.equal(facts.declared('shop node\nbefore=shop migrate').before.get('shop'), 'migrate')
  assert.equal(facts.declared('shop node').before.size, 0)
  assert.equal(facts.declared('shop node\nafter=shop warm').after.get('shop'), 'warm')
})

test('the bounds and headers of an application are told, and only what the host takes is sent', () => {
  const { proxied, headers } = facts.declared("shop node\nproxy=shop 50 30\nheader=shop X-A default-src 'self'; b")
  assert.deepEqual(proxied.get('shop'), { body: 50, seconds: 30 })
  assert.deepEqual(headers, [{ name: 'shop', header: 'X-A', value: "default-src 'self'; b" }])
  assert.ok(facts.isBody('2048') && facts.isDelay('3600') && facts.isHeader('X-Frame-Options') && facts.isHeaderValue('a; "b"'))
  for (const wrong of ['0', '2049', '01', '1.5', '']) assert.ok(!facts.isBody(wrong), wrong)
  for (const wrong of ['Set-Cookie', 'X Y', '1X', '']) assert.ok(!facts.isHeader(wrong), wrong)
  for (const wrong of ['$host', 'a\\', 'é', '']) assert.ok(!facts.isHeaderValue(wrong), wrong)
})

test('an application pushed to shows its keys, and only a public key is sent', () => {
  const { pushed, keys } = facts.declared('shop node\npush=shop main\nkey=shop ana ssh-ed25519')
  assert.equal(pushed.get('shop'), 'main')
  assert.deepEqual(keys, [{ name: 'shop', label: 'ana', kind: 'ssh-ed25519' }])
  assert.equal(facts.publicKey(' ssh-ed25519 AAAAC3Nz ana@desk\n'), 'ssh-ed25519 AAAAC3Nz')
  for (const wrong of ['-----BEGIN OPENSSH PRIVATE KEY-----', 'ssh-rsa AAAAB3', 'ssh-ed25519 AAAA"x', '']) assert.equal(facts.publicKey(wrong), null, wrong)
  assert.equal(facts.wizardProblem(0, { kind: 'site', source: facts.PUSHED, branch: 'main' }), null)
  assert.equal(facts.wizardProblem(0, { kind: 'site', source: 'pushed', branch: 'main' }), 'badSource')
})

test('an application stopped for want of visitors is asleep, not stopped', () => {
  const agents = [{ agent: 'web-1', online: true, place: { project: 'p', environment: 'e' } }]
  const read = (declared, active) => new Map([
    ['web-1 capabilities', { id: 1, output: 'services=nidril-app-shop\nmanaged=nidril-app-shop' }],
    ['web-1 declared', { id: 2, output: declared }],
    ['web-1 inspect nidril-app-shop', { id: 3, output: `ActiveState=${active}\nSubState=dead` }],
  ])
  const state = (declared, active) => facts.services({ agents, jobs: [], readings: read(declared, active), tiles: [] })[0].state
  assert.equal(facts.declared('shop node\nsleep=shop 15').sleeping.get('shop'), '15')
  assert.equal(state('shop node\nsleep=shop 15', 'inactive'), 'asleep')
  assert.equal(state('shop node', 'inactive'), 'stopped')
  assert.notEqual(state('shop node\nsleep=shop 15', 'failed'), 'asleep')
})

test('the database given to each application is read from the declarations', () => {
  const { items, attached, hooks } = facts.declared('ledger database\nshop node\nattached=shop ledger\nhook=shop cms')
  assert.deepEqual(hooks, [{ name: 'shop', label: 'cms' }])
  assert.deepEqual([...attached], [['shop', 'ledger']])
  assert.equal(items.length, 2)
})

test('build settings are sent without what is usual, and refused when they lead elsewhere', () => {
  const given = { folder: 'apps/web', script: '', start: 'serve', node: '22', watch: 'apps/web,  packages' }
  assert.equal(facts.recipe(given), 'folder=apps/web start=serve node=22 watch=apps/web,packages')
  assert.equal(facts.recipe({ folder: '', watch: ' ' }), 'usual')
  for (const wrong of [{ folder: '../other' }, { folder: '/etc' }, { folder: '-x' }, { script: 'a b' }, { node: '8' }, { watch: 'a, ..' }]) assert.equal(facts.recipe(wrong), null)
  assert.deepEqual(facts.declared('shop node\nrecipe=shop folder=apps/web node=22').recipes.get('shop'), { folder: 'apps/web', node: '22' })
})

test('each forge has its own page for webhooks', () => {
  assert.equal(facts.webhookSettings('https://github.com/me/shop.git'), 'https://github.com/me/shop/settings/hooks/new')
  assert.equal(facts.webhookSettings('https://gitlab.example.org/me/shop'), 'https://gitlab.example.org/me/shop/-/hooks')
  assert.equal(facts.webhookSettings('https://git.example.org/me/shop/'), 'https://git.example.org/me/shop/settings/hooks')
})

test('a suspended task keeps its pace, and another may only run on demand', () => {
  const told = facts.declared('shop node\nschedule=shop clean daily\nschedule=shop import never\nsuspended=shop clean').schedules
  assert.deepEqual(told.map(({ script, pace, isSuspended }) => [script, pace, isSuspended]), [['clean', 'daily', true], ['import', 'never', false]])
})

test('the pages seen are read with where their visitors came from', () => {
  const seen = facts.audience('at=1\nviews 3 0,0,0,0,0,1,2\npage 2 /caf%C3%A9\npage 1 /%E0\nfrom 2 search.test')
  assert.deepEqual(seen, { total: 3, days: [0, 0, 0, 0, 0, 1, 2], pages: [{ name: '/café', count: 2 }, { name: '/%E0', count: 1 }], sources: [{ name: 'search.test', count: 2 }] })
  assert.equal(facts.audience(undefined), null)
  assert.ok(facts.measures('web', 'visited=shop').some(({ action }) => action === 'visits shop'))
  assert.ok(facts.declared('shop node\naudience=shop').audience.has('shop'))
})

test('the copy of the key is proven, not proven, or not told by an older host', () => {
  const told = (line) => facts.backups(`last=100\nstorage=ok\nplace=elsewhere\n${line}size=1\ncopies=1\ntrial=never`, 100)
  assert.deepEqual([told('key=90\n').isKeyKnown, told('key=90\n').keyAt], [true, 90])
  assert.deepEqual([told('key=-\n').isKeyKnown, told('key=-\n').keyAt], [true, null])
  assert.equal(told('').isKeyKnown, false)
})

test('an application opens to some groups, or to whoever signs in', () => {
  const { joined, among } = facts.declared('shop node\nwiki image\njoin=shop\njoin=wiki\namong=wiki editors,writers\namong=odd')
  assert.deepEqual([...joined], ['shop', 'wiki'])
  assert.deepEqual([...among], [['wiki', ['editors', 'writers']]])
  assert.deepEqual(facts.circles(' writers, editors writers '), ['editors', 'writers'])
  assert.deepEqual(facts.circles(''), [])
  for (const wrong of ['Editors', 'a&b', '-a', 'a b c d e f g h i']) assert.equal(facts.circles(wrong), null)
})

test('the worst disk comes first, and an old reading vouches for none', () => {
  const output = 'at=1000\ndisk sda good - 34 100 - Maker_One\ndisk sdb worn pending:8,odd:1 - - - -\narray md0 bad missing:1\ndisk vda unknown - - - - -\ndisk sdc strange - - - - -'
  const { at, found } = facts.disks(output, 1060)
  assert.equal(at, 1000)
  assert.deepEqual(found.map((one) => [one.name, one.state]), [['md0', 'bad'], ['sdb', 'worn'], ['vda', 'unknown'], ['sdc', 'unknown'], ['sda', 'good']])
  assert.deepEqual(found[0].signs, [{ sign: 'missing', count: 1 }])
  assert.deepEqual(found[1].signs, [{ sign: 'pending', count: 8 }])
  assert.deepEqual([found[4].heat, found[4].hours, found[4].used, found[4].model], [34, 100, null, 'Maker One'])
  assert.deepEqual(facts.disks(output, 1000 + 86401).found.map((one) => one.state), ['bad', 'worn', 'unknown', 'unknown', 'unknown'])
  assert.equal(facts.disks(undefined, 1), null)
})

test('what no longer receives fixes comes first, and nothing unknown is said to be fine', () => {
  const output = 'at=1000\ntable=900\nold=yes\ntotal=7\nunread=wiki,stock\nitem supported nuxt 4.2.1 - blog\nitem supported debian 12 2028-06-30 shop\nitem unknown system - - box\nitem ending nextjs 15.1.2 2027-01-31 shop\nitem ended node 20.19.1 2026-04-30 shop\nitem odd thing 1 - shop\nitem short'
  const read = facts.support(output, 1060)
  assert.deepEqual([read.at, read.table, read.isTableOld, read.unread, read.left], [1000, 900, true, ['wiki', 'stock'], 1])
  assert.deepEqual(read.items.map((one) => [one.name, one.version, one.state]), [['Node.js', '20.19.1', 'ended'], ['Next.js', '15.1.2', 'ending'], [null, null, 'unknown'], ['thing', '1', 'unknown'], ['Nuxt', '4.2.1', 'supported'], ['Debian', '12', 'supported']])
  assert.deepEqual([read.items[0].until, read.items[4].until], [Date.UTC(2026, 3, 30) / 1000, null])
  assert.deepEqual(facts.support(output, 1000 + 86401).items.map((one) => one.state), ['ended', 'ending', 'unknown', 'unknown', 'unknown', 'unknown'])
  assert.equal(facts.support(undefined, 1), null)
  assert.ok(facts.measures('web-1', 'support=on').some(({ action }) => action === 'support'))
  assert.ok(!facts.measures('web-1', 'audit=on').some(({ action }) => action === 'support'))
})

test('each key is told with its account, and what makes it doubtful', () => {
  const output = 'at=9\naccount root 0 locked root yes\nkey root ED25519 256 SHA256:a full configuration 5 laptop\nkey root RSA 2048 SHA256:b limited hand - -\nkey root unknown - - - - -\naccount ana 1000 odd - no'
  const { at, accounts: [root, ana] } = facts.accounts(output)
  assert.equal(at, 9)
  assert.deepEqual([root.password, root.rights, root.hasSsh, root.keys.length], ['locked', 'root', true, 3])
  const [first, second, third] = root.keys
  assert.deepEqual([first.comment, first.last, first.isWeak, first.isLimited, first.isByHand], ['laptop', 5, false, false, false])
  assert.deepEqual([second.comment, second.last, second.isWeak, second.isLimited, second.isByHand], [null, null, true, true, true])
  assert.equal(third.print, null)
  assert.deepEqual([ana.password, ana.rights, ana.hasSsh, ana.keys], ['unknown', null, false, []])
  assert.equal(facts.accounts(undefined), null)
})

test('a prepared system is told with what changes, and how the last attempt ended', () => {
  const output = 'at=9\nversion=26.11.1\ndated=3\nnewer=5\ndoing=-\nended=restored 8\nrestarts=off\nrestart=yes\nback=2\nready=abc restart 5\ncount=90\nchange curl 1.0 1.1,1.2\nchange new - 1.0\nchange odd\ngeneration 7 4 26.11.1 current\ngeneration 6 1 - booted'
  const seen = facts.system(output)
  assert.deepEqual([seen.version, seen.dated, seen.newer, seen.isLatest, seen.doing, seen.back], ['26.11.1', 3, 5, false, null, 2])
  assert.deepEqual(seen.ended, { word: 'restored', at: 8, isFailed: true })
  assert.deepEqual([seen.canRestart, seen.mustRestart, seen.count], [false, true, 90])
  assert.deepEqual(seen.ready, { id: 'abc', mustRestart: true, dated: 5 })
  assert.deepEqual(seen.changes, [{ name: 'curl', from: '1.0', to: '1.1,1.2' }, { name: 'new', from: null, to: '1.0' }])
  assert.deepEqual(seen.generations.map((one) => [one.number, one.isCurrent, one.isBooted]), [[7, true, false], [6, false, true]])
  const quiet = facts.system('at=9\nnewer=none\ndoing=apply\nended=invented 3')
  assert.deepEqual([quiet.isLatest, quiet.newer, quiet.doing, quiet.ended, quiet.ready], [true, null, 'apply', null, null])
  assert.equal(facts.system(undefined), null)
  assert.ok(facts.measures('web-1', 'system=on').some((one) => one.action === 'system'))
})

test('the systems of a host are told with what they are for, and what was changed without Nidril', () => {
  const output = 'at=9\ndrift running 4\ndrift invented 4\ngeneration 42 7 26.11.1 boots -\ngeneration 41 6 26.11.0 runs,started -\ngeneration 7 1 - apart before-move\ngeneration odd'
  const { at, drifts, items: [next, running, kept], items } = facts.generations(output)
  assert.deepEqual([at, drifts, items.length], [9, [{ what: 'running', since: 4 }], 3])
  assert.deepEqual([next.number, next.isNext, next.isRunning, next.name], [42, true, false, null])
  assert.deepEqual([running.isRunning, running.isStarted, running.isApart], [true, true, false])
  assert.deepEqual([kept.version, kept.name, kept.isApart, kept.isRunning], [null, 'before-move', true, false])
  assert.equal(facts.generations(undefined), null)
  assert.deepEqual(facts.generations('at=9'), { at: 9, drifts: [], items: [] })
  assert.ok(facts.measures('web-1', 'generations=on').some((one) => one.action === 'generations'))
  assert.ok(!facts.measures('web-1', 'system=on').some((one) => one.action === 'generations'))
})

test('a component is looked for by its name only, and told with who holds it', () => {
  assert.equal(facts.usesAction(' openssl '), 'uses openssl')
  assert.equal(facts.usesAction('@scope/name'), 'uses @scope/name')
  for (const text of ['', 'a', 'two words', 'x;id', 'a'.repeat(65), null]) assert.equal(facts.usesAction(text), null)
  const { total, items } = facts.components('total=70\nshop lodash 4.17.15 npm\nhost openssl 3.5.9 -\nodd line')
  assert.equal(total, 70)
  assert.deepEqual(items, [{ application: 'shop', name: 'lodash', version: '4.17.15', kind: 'npm' }, { application: 'host', name: 'openssl', version: '3.5.9', kind: null }])
  assert.deepEqual(facts.components(undefined), { total: 0, items: [] })
})

test('scripts are told with what they ask for, and started with values that suit them', () => {
  const seen = facts.scripts('at=900\ncount=3\nrun clean 100 74 ok schedule days=30\nrun export 800 12 timeout after:clean month=12;format=csv\nrun odd 1 1 unheard asked -\nscript clean Sun_04:00 suspended 850 - 60 -\ntext clean Free the disk\nparam clean days number 30 1..365\nscript export - - - - 15 clean\nparam export format choice - csv,json')
  const [clean, sent] = seen.items
  assert.deepEqual([seen.total, clean.schedule, clean.isSuspended, clean.since, clean.text, sent.after, sent.text], [3, 'Sun 04:00', true, 850, 'Free the disk', 'clean', null])
  assert.deepEqual(clean.values, [{ key: 'days', type: 'number', given: '30', choices: null, min: 1, max: 365 }])
  assert.deepEqual(seen.runs.map(({ name, end, why, from }) => [name, end, why, from]), [['export', 'scriptLate', 'after', 'clean'], ['clean', 'succeeded', 'calendar', null]])
  assert.equal(facts.scriptAction(clean, { days: '7' }), 'script run clean days=7')
  for (const days of ['0', '366', 'x', '', '1;id', undefined]) assert.equal(facts.scriptAction(clean, { days }), null)
  assert.equal(facts.scriptAction(sent, { format: 'xml' }), null)
  assert.equal(facts.scriptAction({ name: 'plain', values: [] }, {}), 'script run plain')
  assert.equal(facts.scripts(undefined), null)
  assert.deepEqual(facts.capabilities('services=nidril-script-clean,podman-wiki').services, ['podman-wiki'])
})

test('who is told what happens is read with what was sent', () => {
  const seen = facts.events('at=9\nreceiver chat silent 2 - unsigned alert.over\nreceiver bad unusable 0 - - -\nreceiver odd unheard 0 - - -\nsent 0123456789ab chat alert.over web-1 waiting 1 8 -\nsent 0123456789ab chat unheard web-1 sent 1 8 200')
  assert.deepEqual(seen.receivers.map(({ name, state, waiting, isSigned, kinds }) => [name, state, waiting, isSigned, kinds]), [['chat', 'silent', 2, false, ['alert.over']], ['bad', 'unusable', 0, false, []]])
  assert.deepEqual(seen.sent, [{ id: '0123456789ab', receiver: 'chat', kind: 'alert_over', subject: 'web-1', state: 'waiting', attempts: 1, at: 8, code: null }])
  assert.equal(facts.events('refused'), null)
})

test('what takes the disk is told by size, with what can be given back', () => {
  const read = facts.space('at=9\nmissed=images,odd\noffered=clean-store\ndisk / 100 60 40\nfree clean-store 30 7\nfree clean-images 7 5\npart store nix 50\npart strange x 1\npart others - 3')
  assert.equal(read.at, 9)
  assert.deepEqual(read.missed, ['images'])
  assert.deepEqual(read.places, [{ name: '/', size: 100, used: 60, left: 40 }])
  assert.deepEqual(read.parts, [{ kind: 'store', name: 'nix', size: 50 }, { kind: 'others', name: null, size: 3 }])
  assert.deepEqual(read.freed.map((one) => [one.script, one.days, one.size, one.isOffered]), [['clean-store', 30, 7, true], ['clean-images', 7, 5, false]])
  assert.equal(facts.space(undefined), null)
})

test('an address elsewhere is read, and a host that reaches nothing is named', () => {
  const { watched, items } = facts.declared('shop node\npartner watch\nwatch=partner https://partner.example.org/health')
  assert.deepEqual(watched, [{ name: 'partner', address: 'https://partner.example.org/health' }])
  assert.deepEqual(items.map(({ name }) => name), ['shop'])
  const seen = (output) => facts.probes(output, 1060)
  assert.deepEqual(seen('at=1000\npartner up 5 100 60\nexpiring=partner').items.map((one) => [one.name, one.isEnding]), [['partner', true]])
  assert.equal(seen('at=1000\ncut=yes\npartner unknown - - -').isCut, true)
  assert.equal(seen('at=1000\npartner up 5 100 60').isCut, false)
})

test('only a page or a port of another machine is called', () => {
  for (const good of ['https://partner.example.org', 'https://partner.example.org/a/b', 'http://192.0.2.1:8080/', 'tcp://mail.example.org:25']) assert.ok(facts.isCalled(good), good)
  for (const bad of ['', 'partner.example.org', 'https://me:x@example.org', 'https://example.org/?a=1', 'tcp://example.org', 'file:///etc/passwd', 'https://localhost/']) assert.ok(!facts.isCalled(bad), bad)
})

test('portals and links are told apart from applications', () => {
  const { portals, links, items, among } = facts.declared('shop node\nhome portal\njoin=home\nwiki link\nlink=wiki https://wiki.example.org\namong=wiki editors')
  assert.deepEqual([portals, links], [['home'], [{ name: 'wiki', address: 'https://wiki.example.org' }]])
  assert.deepEqual(items.map(({ name }) => name), ['shop'])
  assert.deepEqual([...(among.get('wiki') ?? [])], ['editors'])
})

test('a silence is read until it is over, and a weekly one always', () => {
  const output = 'until shop 2000 moving it\nuntil wiki 900 before\neach host mon,sun,odd 22:00-02:00 Europe/Paris night work'
  assert.deepEqual(facts.silences(output, 1000), [
    { name: 'shop', end: 2000, reason: 'moving it' },
    { name: 'host', days: ['mon', 'sun'], span: '22:00-02:00', zone: 'Europe/Paris', reason: 'night work' },
  ])
  assert.deepEqual(facts.silences(undefined, 1000), [])
})

test('the hours and the reason of a silence are plain', () => {
  for (const good of ['02:00-04:00', '23:30-00:10']) assert.ok(facts.isSpan(good), good)
  for (const bad of ['', '2:00-4:00', '24:00-01:00', '02:00-02:00', '02:60-03:00']) assert.ok(!facts.isSpan(bad), bad)
  assert.ok(facts.isReason("été, à l'atelier"))
  for (const bad of ['', '  ', '$(id)', 'a\nb', 'é'.repeat(41)]) assert.ok(!facts.isReason(bad), bad)
})

test('what bears the same label is found on every host, and the answer to an order is the publication after it', () => {
  const said = (output) => ({ output })
  const readings = new Map([
    [facts.readingKey('lab', 'declared'), said('shop node\nlabels=shop front,night\nlabels=api front')],
    [facts.readingKey('edge', 'declared'), said('web site\nlabels=web front')],
  ])
  const agents = [{ agent: 'lab' }, { agent: 'edge' }, { agent: 'silent' }]
  assert.deepEqual(facts.labelled({ agents, readings }), [
    { label: 'front', members: [{ agent: 'lab', name: 'shop' }, { agent: 'lab', name: 'api' }, { agent: 'edge', name: 'web' }] },
    { label: 'night', members: [{ agent: 'lab', name: 'shop' }] },
  ])
  const before = '9 failed beta - 1 1 1\n4 succeeded live - 1 1 1'
  assert.equal(facts.lastLive(before), 4)
  assert.equal(facts.lastLive(''), 0)
  assert.equal(facts.answered(before, 4), null)
  // A later one, pushed meanwhile, is not the answer.
  assert.equal(facts.answered(`12 running live - 1 1 -\n10 failed live - 1 1 1\n${before}`, 4), 'failed')
  assert.equal(facts.answered(`10 skipped live - 1 1 1\n${before}`, 4), 'succeeded')
  assert.deepEqual(facts.tally([{ state: 'succeeded' }, { state: 'failed' }, { state: 'succeeded' }]), { done: 2, rest: 1 })
})

test('a task from elsewhere is late once its time has passed, and never said to be fine before it called', () => {
  const output = 'address=https://signals.test\nsignal copy 3600 1000 ok 4960\nsignal night 86400 - ok 9000\nsignal broken 60 1000 failed 9000\nsignal odd'
  const { address, items } = facts.signals(output, 2000)
  assert.equal(address, 'https://signals.test')
  assert.deepEqual(items.map(({ name, state, last }) => [name, state, last]), [['copy', 'signalHeard', 1000], ['night', 'signalWaiting', null], ['broken', 'failed', 1000]])
  assert.deepEqual(facts.signals(output, 9000).items.map(({ state }) => state), ['signalLate', 'signalLate', 'failed'])
  assert.deepEqual(facts.signals(undefined, 1), { address: null, items: [] })
  const told = facts.declared('copy signal\nsignal=copy 24h\nshop node')
  assert.deepEqual([told.signals, told.items.map(({ name }) => name)], [['copy'], ['shop']])
})

test('the usual alerts that are off are told, and nothing else is taken for one', () => {
  const told = facts.declared('shop node\nquiet=load,other,memory')
  assert.deepEqual([told.quiet, told.items.length], [['load', 'memory'], 1])
  assert.deepEqual(facts.declared(undefined).quiet, [])
})

test('the files a container reads of another one are told with their folder, and only a folder is taken', () => {
  const told = facts.declared('photos image\ngallery image\nmounted=gallery photos /srv/photos')
  assert.deepEqual(told.mounted, [{ name: 'gallery', owner: 'photos', folder: '/srv/photos' }])
  for (const folder of ['/data', '/srv/my-photos']) assert.ok(facts.isMountable(folder), folder)
  for (const folder of ['', '/', 'data', '/a/', '/a/../b', '/a:rw', '/a b', '/-a']) assert.ok(!facts.isMountable(folder), folder)
})

test('a service that is only looked at is told as it is, and never counted among the applications', () => {
  const output = 'mail postfix active 1700000000\nold gone@1 absent -\nodd one strange 1\nbroken'
  assert.deepEqual(facts.units(output).map(({ name, state, since }) => [name, state, since]), [['mail', 'online', 1700000000], ['old', 'unitAbsent', null], ['odd', 'unmeasured', 1]])
  assert.deepEqual(facts.declared('mail unit\nshop node').items.map(({ name }) => name), ['shop'])
  for (const unit of ['postfix', 'getty@tty1', 'my_app-2.x']) assert.ok(facts.isUnit(unit), unit)
  for (const unit of ['', '-a', 'a b', 'a/b', 'a;b', 'postfix.service']) assert.ok(!facts.isUnit(unit), unit)
})

test('the applications that ask for a certificate are told', () => {
  assert.deepEqual([...facts.declared('wiki image\nshop node\nvouched=wiki').vouched], ['wiki'])
  assert.equal(facts.declared(undefined).vouched.size, 0)
})

test('the paths whose answers are kept are told and checked', () => {
  assert.deepEqual(facts.declared('wiki image\ncached=wiki /assets/* 60').cached, [{ name: 'wiki', path: '/assets/*', seconds: 60 }])
  assert.ok(facts.isCached('/assets/*', '2592000') && facts.isCached('/logo.svg', '1'))
  for (const [path, seconds] of [['/*', '5'], ['/', '5'], ['/a', '0'], ['/a', '2592001'], ['/hooks/*', '5'], ['a', '5']]) assert.ok(!facts.isCached(path, seconds), path)
})

test('an application whose creation is no longer known is still what its host says', () => {
  const read = readings([['web-1 capabilities', 1, CAPABILITIES], ['web-1 declared', 3, 'shop node\nwiki image']])
  const rows = rowsOf({ readings: read })
  const made = (name) => rows.find((row) => row.name === name).made
  assert.deepEqual(made('shop'), { kind: 'node', source: null, branch: null, database: null, cache: null })
  assert.equal(made('wiki').kind, 'image')
  assert.equal(rows.find((row) => row.name === 'nginx').made, null)
})

test('the shares of a host, and who is given them, are told', () => {
  assert.deepEqual(facts.capabilities('changes=connect\nshares=nas,films').shares, ['nas', 'films'])
  assert.deepEqual(facts.capabilities('changes=').shares, [])
  assert.deepEqual(facts.declared('wiki image\nconnected=wiki nas /library').connected, [{ name: 'wiki', share: 'nas', folder: '/library' }])
})

test('the authority of a host is told apart from the certificates', () => {
  const output = 'at=1\nauthority MIIBq+/=\nnotes.home.lan valid 100'
  assert.equal(facts.authority(output), 'MIIBq+/=')
  assert.equal(facts.authority('at=1\nauthority.home.lan valid 100'), null)
  assert.deepEqual(facts.certificates(output, 0).map(({ name }) => name), ['notes.home.lan'])
})

test('what an application measures of itself is told, with its limit', () => {
  const { published } = facts.metrics('tool=prometheus\nat=1\npublished shop ok 12 2000\npublished wiki over 2500 2000\npublished odd else 1 2')
  assert.deepEqual(published, [{ name: 'shop', state: 'ok', count: 12, limit: 2000 }, { name: 'wiki', state: 'over', count: 2500, limit: 2000 }])
  assert.equal(facts.declared('shop node\nscraped=shop /metrics').scraped.get('shop'), '/metrics')
  assert.ok(facts.isOwnPath('/metrics') && !facts.isOwnPath('/') && !facts.isOwnPath('/a/*') && !facts.isOwnPath('metrics'))
})

test('an alert on a measure is written, read back and tried', () => {
  const rule = { how: 'share', measure: 'asked{code=5*}', whole: 'asked', window: '5m', side: 'above', bound: '2.5' }
  const text = 'share asked{code=5*} of asked 5m above 2.5'
  assert.equal(facts.ruleText(rule), text)
  assert.deepEqual(facts.ruleOf(text), rule)
  assert.equal(facts.ruleOf('rate orders 60m below 1').whole, '')
  for (const wrong of [{ measure: 'a b' }, { whole: '' }, { bound: '-1' }, { bound: '01' }, { how: 'median' }, { window: '5' }]) assert.equal(facts.ruleText({ ...rule, ...wrong }), null)
  for (const wrong of ['', 'rate a', 'rate a 5m above 1 x', 'share a 5m above 1']) assert.equal(facts.ruleOf(wrong), null)
  assert.deepEqual(facts.declared(`shop node\nrule=shop failing ${text}\nrule=shop odd what`).ruled, [{ name: 'shop', label: 'failing', rule }])
  assert.deepEqual(facts.metrics('at=1\nrule shop failing firing 3.400\nrule shop few unknown -\nrule shop odd else 1').rules, [{ name: 'shop', label: 'failing', state: 'firing', value: 3.4 }, { name: 'shop', label: 'few', state: 'unknown', value: null }])
  assert.deepEqual(facts.foreseen('from=60\npoints=6\nfired=3\nminutes=4\nlast=-\nleast=1\nmost=9.1\nnow=-'), { from: 60, points: 6, fired: 3, minutes: 4, last: null, least: 1, most: 9.1, now: null })
  assert.equal(facts.foreseen('kept measures unreadable'), null)
})

test('a figure of a tile is written and read back, its key by name only', () => {
  const figure = { path: '/api/stats', field: 'data.0.sold', header: 'X-Key', variable: 'STATS_KEY' }
  assert.equal(facts.figureText(figure), '/api/stats data.0.sold X-Key STATS_KEY')
  assert.equal(facts.figureText({ ...figure, header: '', variable: '' }), '/api/stats data.0.sold')
  for (const wrong of [{ path: 'a' }, { field: 'a..b' }, { header: '' }, { header: 'Host' }, { variable: 'A-B' }]) assert.equal(facts.figureText({ ...figure, ...wrong }), null)
  const { indicated } = facts.declared('shop node\nindicator=shop sold /api/stats data.0.sold X-Key STATS_KEY\nindicator=shop left /api/stats left\nindicator=shop odd /a b c')
  assert.deepEqual(indicated, [{ name: 'shop', label: 'sold', ...figure }, { name: 'shop', label: 'left', path: '/api/stats', field: 'left', header: null, variable: null }])
})

test('a board given as a file is read whole or not at all', () => {
  const board = { version: 1, name: 'shop', panels: [{ kind: 'host', title: 'Load', host: 'a', measure: 'cpu', hours: 24 }] }
  assert.deepEqual(facts.boardOfFile(JSON.stringify(board)), board)
  for (const wrong of ['', 'null', '[]', '{', JSON.stringify({ ...board, version: 2 }), JSON.stringify({ ...board, name: 'A b' }), JSON.stringify({ ...board, panels: {} })]) assert.equal(facts.boardOfFile(wrong), null)
})

test('a panel is read where it was made, or where its application is', () => {
  const rows = [{ agent: 'b', name: 'shop', unit: 'nidril-app-shop', readable: true }, { agent: 'c', name: 'shop', unit: 'nidril-app-shop', readable: false }]
  const journal = { kind: 'journal', host: 'a', application: 'shop', words: 'refused' }
  const place = facts.placeOf(journal, rows, [])
  assert.equal(place.agent, 'b')
  assert.equal(facts.questionOf(journal, place), 'find nidril-app-shop refused')
  assert.equal(facts.questionOf({ ...journal, words: '' }, place), 'logs nidril-app-shop')
  const measure = { kind: 'measure', host: 'c', application: 'shop', measure: 'rate orders 5m', hours: 6 }
  assert.equal(facts.placeOf(measure, rows, []).agent, 'c')
  assert.equal(facts.questionOf(measure, facts.placeOf(measure, rows, [])), 'draw shop rate orders 5m 6h')
  assert.equal(facts.placeOf({ ...measure, application: 'wiki' }, rows, []), null)
  const host = { kind: 'host', host: 'a', measure: 'cpu', hours: 1 }
  assert.equal(facts.placeOf(host, rows, [{ agent: 'b' }, { agent: 'c' }]), null)
  assert.equal(facts.questionOf(host, facts.placeOf(host, rows, [{ agent: 'b' }])), 'draw host cpu 1h')
})

test('a drawing keeps its gaps, and says nothing when nothing was measured', () => {
  assert.deepEqual(facts.drawing('from=100\nstep=60\nvalues=-,2,-4.5,-'), { from: 100, step: 60, points: [null, 2, -4.5, null], least: -4.5, most: 2, last: null })
  assert.equal(facts.drawing('from=100\nstep=60\nvalues=-,-').most, null)
  assert.equal(facts.drawing(''), null)
  assert.equal(facts.reckoningText({ how: 'share', measure: 'a', whole: 'b', window: '5m' }), 'share a of b 5m')
  assert.equal(facts.reckoningText({ how: 'rate', measure: 'a)', whole: '', window: '5m' }), null)
})

test('a device is given what it needs to come in, and is not an application', () => {
  const key = `${'a'.repeat(42)}8=`
  const one = facts.network(`tool=wireguard\nkey=${key}\nendpoint=home.example:51820\nnetwork=10.90.7.0/24\ndevice phone 10.90.7.2 - 0 0\ndevice desk 10.90.7.3 1767225600 12 34\ndevice odd`)
  assert.deepEqual(one.devices, [{ name: 'phone', address: '10.90.7.2', seen: null, received: 0, sent: 0 }, { name: 'desk', address: '10.90.7.3', seen: 1767225600, received: 12, sent: 34 }])
  const text = facts.tunnelText({ ...one, secret: 'own', address: '10.90.7.2' })
  assert.equal(text, `[Interface]\nPrivateKey = own\nAddress = 10.90.7.2/32\n\n[Peer]\nPublicKey = ${key}\nEndpoint = home.example:51820\nAllowedIPs = 10.90.7.0/24\nPersistentKeepalive = 25\n`)
  assert.equal(facts.network(''), null)
  const { items, numbered } = facts.declared('shop node\nphone device\nnumbered=phone 2')
  assert.deepEqual(items.map(({ name }) => name), ['shop'])
  assert.equal(numbered.get('phone'), 2)
  assert.ok(facts.isTunnelKey(key) && !facts.isTunnelKey(key.slice(1)) && !facts.isTunnelKey(`${'a'.repeat(42)}9=`))
})

test('the domains of customers are told with how far each got', () => {
  const told = facts.domains('application=shop\nmost=50\nserved=1\ndomain a.example served 1767225600\ndomain b.example refused 1767225700\ndomain odd served')
  assert.equal(told.application, 'shop')
  assert.deepEqual([told.served, told.most], [1, 50])
  assert.deepEqual(told.items, [{ name: 'a.example', state: 'served', at: 1767225600 }, { name: 'b.example', state: 'refused', at: 1767225700 }])
  assert.deepEqual(facts.domains('').items, [])
  assert.equal(facts.declared('shop node\nadmitted=shop /known').admitted.get('shop'), '/known')
})

test('the line of a hidden host is up while it is heard of', () => {
  const line = facts.uplink('key=abc\ngateway=gateway.example:51820\naddress=10.90.7.4\nseen=1000\nreceived=5\nsent=6')
  assert.deepEqual(line, { key: 'abc', gateway: 'gateway.example:51820', address: '10.90.7.4', seen: 1000 })
  assert.ok(facts.isLineUp(line.seen, 1200) && !facts.isLineUp(line.seen, 1400))
  assert.equal(facts.isLineUp(facts.uplink('key=abc\nseen=0').seen, 100), false)
  const { items, relayed, uplink } = facts.declared('shop node\nphotos relay\ngateway uplink\nrelayed=photos photos.example home https')
  assert.deepEqual(items.map(({ name }) => name), ['shop'])
  assert.deepEqual(relayed, [{ name: 'photos', domain: 'photos.example', device: 'home', how: 'https' }])
  assert.equal(uplink, 'gateway')
})

test('a NAS is as well as the worst of what it says', () => {
  const said = 'nas truenas here 1000\nkey writes\npools 2\npool tank bad degraded:42%\npool boot good online\ndisks 4\nalerts 1\nalert worn Update the keys\nunread apps'
  const read = facts.nas(said, 1100)
  assert.equal(read.state, 'bad')
  assert.ok(read.canWrite)
  assert.deepEqual([read.counts, read.unread, read.alerts], [{ pools: 2, disks: 4, apps: null, alerts: 1 }, ['apps'], [{ state: 'worn', text: 'Update the keys' }]])
  assert.equal(facts.nas(said, 9000).state, 'unknown')
  assert.equal(facts.nas('nas unraid silent 1000', 1100).state, 'bad')
  assert.equal(facts.nas('nothing', 1100), null)
  assert.ok(facts.measures('a', 'nas=attic').some(({ action }) => action === 'nas attic'))
})

test('what a repository asks for is shown step by step, and asked as it is', () => {
  const action = 'together shop + create node shop https://forge.example/me/shop main + schedule shop clean daily'
  const read = facts.proposal(`about=A shop\nneeds=API_KEY of the mailer\nneeds=TOKEN\naction=${action}`)
  assert.deepEqual(read, { action, about: 'A shop', needs: [{ name: 'API_KEY', text: 'of the mailer' }, { name: 'TOKEN', text: '' }], left: [], steps: ['create node shop https://forge.example/me/shop main', 'schedule shop clean daily'] })
  assert.equal(facts.proposal('about=x\naction=remove shop'), null)
  assert.deepEqual(facts.proposal(`about=Procfile\nleft=5 pace\nleft=6 other\naction=${action}`).left, [{ at: 5, why: 'pace' }])
})

test('what a repository is gives its plan, or the ways to choose from', () => {
  const plan = (kind) => `together shop + create ${kind} shop https://forge.example/me/shop main`
  const one = facts.recognised(`note=port\nkind=dockerfile 8080\naction=${plan('dockerfile')} 8080`)
  assert.deepEqual(one, { kind: { kind: 'dockerfile', detail: '8080' }, choices: [], unhandled: [], notes: ['port'] })
  const output = `unhandled=flake.nix\nnote=other\nchoice=procfile -\nabout=Procfile\nleft=3 type\nplan=${plan('node')}\nchoice=dockerfile 3000\nplan=${plan('dockerfile')} 3000`
  const several = facts.recognised(output)
  assert.equal(facts.proposal(output), null)
  assert.deepEqual([several.kind, several.unhandled, several.notes], [null, ['flake.nix'], []])
  assert.deepEqual(several.choices.map(({ kind, detail, plan }) => [kind, detail, plan.action]), [['procfile', '', plan('node')], ['dockerfile', '3000', `${plan('dockerfile')} 3000`]])
  assert.deepEqual(several.choices.map((choice) => choice.plan.left), [[{ at: 3, why: 'type' }], []])
  for (const wrong of ['choice=node -\nplan=remove shop', `choice=flake -\nplan=${plan('node')}`, '', null]) assert.deepEqual(facts.recognised(wrong).choices, [])
})

test('a protected service is told as such, and only it', () => {
  const made = facts.declared('shop node\nnotes database\nprotected=notes')
  assert.deepEqual([...made.guarded], ['notes'])
  assert.equal(facts.declared('shop node').guarded.size, 0)
  assert.ok(facts.capabilities('changes=remove,protect').changes.includes('protect'))
})

test('a certificate taken over is told apart', () => {
  const [one, other] = facts.certificates('a.example.org valid 2000000000 taken\nb.example.org valid 2000000000', 1900000000)
  assert.equal(one.isTaken, true)
  assert.equal(other.isTaken, false)
})

test('what a build is given is told for each application', () => {
  const reading = { id: 1, output: 'key=abc\napp blog\nbuild blog every\napp shop\nbuild shop public\napp wiki\nbuild wiki other' }
  const built = facts.variables(reading, 'lab', []).applications.map(({ name, built }) => [name, built])
  assert.deepEqual(built, [['blog', 'every'], ['shop', 'public'], ['wiki', null]])
})

test('what a front takes of its backend is asked for under public names, without secret keys', () => {
  assert.equal(facts.borrowing('ANON_KEY, PROJECT', 'VITE_', 'URL'), 'address=VITE_URL,ANON_KEY=VITE_ANON_KEY,PROJECT=VITE_PROJECT')
  assert.equal(facts.borrowing('', 'VITE_', 'URL'), 'address=VITE_URL')
  for (const names of ['SERVICE_ROLE_KEY', 'JWT_SECRET', 'A-B', 'URL', Array(13).fill(0).map((_, i) => `A${i}`).join(' ')]) assert.equal(facts.borrowing(names, 'VITE_', 'URL'), null, names)
  assert.equal(facts.borrowing('', 'VITE_', ''), null)
  assert.deepEqual(facts.declared('front site\nbase compose\nborrowed=front base address=VITE_URL,ANON_KEY=VITE_KEY').borrowed, [{ name: 'front', owner: 'base', names: [{ from: 'address', to: 'VITE_URL' }, { from: 'ANON_KEY', to: 'VITE_KEY' }] }])
})

test('a proxy that was there before is told, and is not taken for a port', () => {
  const told = '80 all addresses\n443 all addresses\nheld 80 nginx\nheld 443 traefik\nformer 127.0.0.1:8443'
  assert.deepEqual(facts.openPorts(told).map(({ port }) => port), [80, 443])
  assert.deepEqual(facts.otherProxy(told), { holders: [{ port: 443, name: 'traefik' }], former: '127.0.0.1:8443' })
  assert.equal(facts.otherProxy('80 all addresses\nheld 80 nginx'), null)
  assert.equal(facts.otherProxy(undefined), null)
})

test('what runs without Nidril is told with what can be taken over', () => {
  const read = facts.found('at=5\nmissed=podman\ncontainer Old_notes docker up - docker.io/me/notes:3 8080 /data ready\ncontainer db docker stopped media - - - odd\nunit vsftpd 21,990\ntook wiki docker old 4 ok -\ntook photos docker photos 5 failed room\nbroken line')
  assert.deepEqual(read.containers.map(({ name, isUp, project, image, port, folder, why }) => [name, isUp, project, image, port, folder, why]), [['Old_notes', true, null, 'docker.io/me/notes:3', 8080, '/data', 'ready'], ['db', false, 'media', null, null, null, 'settings']])
  assert.deepEqual(read.units, [{ name: 'vsftpd', ports: ['21', '990'] }])
  assert.deepEqual(read.taken.map(({ name, isDone, why }) => [name, isDone, why]), [['photos', false, 'room'], ['wiki', true, null]])
  assert.deepEqual(read.missed, ['podman'])
  assert.equal(facts.found(undefined), null)
  assert.equal(facts.found('nothing'), null)
  for (const [given, name] of [['Old_notes.1', 'old-notes-1'], ['9--Wiki_', 'wiki'], ['a-very-long-name-of-container', 'a-very-long-name-of'], ['___', '']]) assert.equal(facts.nameFrom(given), name)
  assert.deepEqual(['Wiki', 'wiki', 'nineteen-letters-xy'].map(facts.freeName), ['wiki', 'wiki-2', 'nineteen-letters-2'])
  assert.ok(facts.capabilities('found=on').hasFound && !facts.capabilities('').hasFound)
})

test('hosts linked together say their lines, what they lend and what they use', () => {
  const read = facts.mesh('key=abc\nendpoint=near.example:51821\naddress=10.91.0.1\npeer far 10.91.0.2 1000\npeer third 10.91.0.3 0')
  assert.equal(read.endpoint, 'near.example:51821')
  assert.deepEqual([...read.peers], [['far', 1000], ['third', null]])
  const { items, mesh } = facts.declared('shop node\nmesh mesh\nmeshed=10.91.0.1\npeer=far 10.91.0.2\nserved=shop 28600 far,third\nreached=shop STOCK_URL stock far 28602')
  assert.deepEqual(items.map(({ name }) => name), ['shop'])
  assert.deepEqual(mesh, {
    address: '10.91.0.1',
    peers: [{ name: 'far', address: '10.91.0.2' }],
    served: [{ name: 'shop', port: 28600, hosts: ['far', 'third'] }],
    reached: [{ name: 'shop', variable: 'STOCK_URL', service: 'stock', host: 'far', port: 28602 }],
  })
  assert.equal(facts.freeMeshAddress(['10.91.0.1', '10.91.0.3']), '10.91.0.2')
})

const followed = (flaw, state, more = {}) => ({ agent: 'web-1', application: 'shop', flaw, state, person: null, reason: null, until: null, severity: 'high', score: '7.5', exploited: false, package: 'a', version: '1', fixed_version: '2', exposure: 'public', scanned_at: 1, changed_at: 1, changed_by: null, ...more })

test('the follow-up puts the most urgent first and narrows to an application or a person', () => {
  const all = [followed('CVE-1', 'new', { severity: 'low' }), followed('CVE-2', 'todo', { exploited: true, person: 'Ana' }), followed('CVE-3', 'fixed', { application: 'wiki' }), followed('CVE-4', 'strange')]
  const ids = (wanted) => facts.followed(all, wanted).map((one) => one.id)
  assert.deepEqual(ids(), ['CVE-2', 'CVE-3', 'CVE-1'])
  assert.deepEqual([ids({ application: 'wiki' }), ids({ person: 'Ana' }), ids({ person: facts.NOBODY })], [['CVE-3'], ['CVE-2'], ['CVE-3', 'CVE-1']])
  assert.deepEqual(facts.followed(all).filter(facts.isOpenFlaw).map((one) => one.urgency), ['now', 'watch'])
})

test('a flaw moves one column at a time and never out of the board', () => {
  assert.deepEqual(facts.FLAW_STATES.map((state) => facts.besideFlaw(state, 1)), ['todo', 'progress', 'partial', 'fixed', 'not_applicable', null])
  assert.deepEqual(facts.FLAW_STATES.map((state) => facts.besideFlaw(state, -1)), [null, 'new', 'todo', 'progress', 'partial', 'new'])
  assert.ok(!facts.reasonsNotApplicable.includes('nofix'))
})

test('whoever may deploy an application takes care of it, unless it is denied', () => {
  const agent = { agent: 'web-1', place: { organisation: 'home', project: 'site', environment: 'production' } }
  const rule = (principal, more) => ({ principal, effect: 'allow', verb: 'deploy', organisation: 'home', ...more })
  const rules = [rule('@web'), rule('bob', { verb: 'read' }), rule('eve', { resource: 'wiki' }), rule('max'), rule('max', { effect: 'deny' }), rule('ana', { resource: 'shop' })]
  assert.deepEqual(facts.keepers(rules, { name: 'shop', unit: null }, agent), ['@web', 'ana'])
})

test('the paths of an address that other applications answer', () => {
  const told = facts.declared('shop node\napi node\npath=shop /api api strip public\npath=shop /v2 api\npath=shop /odd').answered
  assert.deepEqual(told, [
    { name: 'shop', path: '/api', to: 'api', isStripped: true, isOpened: true },
    { name: 'shop', path: '/v2', to: 'api', isStripped: false, isOpened: false },
  ])
  for (const path of ['/api', '/a.b/c~d', '/a/b/c/d']) assert.ok(facts.isAnswered(path), path)
  for (const path of ['/', 'api', '/api/', '/api/*', '/a/../b', '/%61', '/a;b', '/a/b/c/d/e', '/hooks/git', '/_nidril', '/oauth2', '/.well-known/a']) assert.ok(!facts.isAnswered(path), path)
})

test('a private repository is read with a key, from a forge someone accepted', async () => {
  const KEY = 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl'
  const { readers } = facts.declared(`shop node\nblog site\nreader=shop ${KEY}\nforge=shop git.test:2222 seen ${KEY}\nreader=blog none\nforge=blog github.com known\nreader=wiki awaited`)
  assert.deepEqual(readers.get('shop'), { key: KEY, isNone: false, forge: { host: 'git.test:2222', state: 'seen', key: KEY } })
  assert.deepEqual(readers.get('blog'), { key: null, isNone: true, forge: { host: 'github.com', state: 'known', key: null } })
  assert.equal(readers.has('wiki'), false)
  assert.equal(await facts.fingerprint(KEY), 'SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU')
  assert.equal(facts.sourceOf('git@github.com:me/shop.git'), 'ssh://git@github.com/me/shop.git')
  assert.equal(facts.deployKeys('ssh://git@github.com/me/shop.git'), 'https://github.com/me/shop/settings/keys/new')
  assert.equal(facts.deployKeys('ssh://git@gitlab.com/me/shop'), 'https://gitlab.com/me/shop/-/settings/repository')
  assert.equal(facts.deployKeys('ssh://git@git.test:2222/me/shop'), 'https://git.test/me/shop/settings/keys')
  assert.equal(facts.webhookSettings('ssh://git@git.test:2222/me/shop.git'), 'https://git.test/me/shop/settings/hooks')
  const values = { kind: 'site', branch: 'main' }
  for (const source of ['git@github.com:me/shop.git', 'ssh://git@git.test:2222/me/shop']) assert.equal(facts.wizardProblem(0, { ...values, source }), null, source)
  for (const source of ['ssh://root@git.test/me/shop', 'ssh://git.test/me/shop', 'ssh://git@-x/me/shop', 'git@git.test:shop']) assert.equal(facts.wizardProblem(0, { ...values, source }), 'badSource', source)
})

test('a name given to a project or a service hides no identifier', () => {
  const entry = (more) => ({ kind: 'project', organisation: 'home', project: 'site', environment: null, agent: null, service: null, name: null, tags: [], quota: null, used: null, ...more })
  const named = [
    entry({ name: 'Boutique', tags: ['client'], quota: 2, used: 2 }),
    entry({ kind: 'environment', environment: 'production', tags: ['client', 'public'] }),
    entry({ kind: 'service', agent: 'web-1', service: 'shop', name: 'Vitrine', tags: ['public'] }),
  ]
  const [shop, blog] = facts.titled([{ agent: 'web-1', name: 'shop', project: 'site' }, { agent: 'web-2', name: 'shop', project: 'site' }], named)
  assert.deepEqual([shop.name, shop.title, shop.tags, shop.isNamed], ['shop', 'Vitrine', ['public'], true])
  assert.deepEqual([blog.title, blog.tags, blog.isNamed], ['shop', [], false])
  const [site] = facts.projects({ agents: [], rows: [shop, blog], tiles: [], named })
  assert.deepEqual([site.name, site.title, site.tags], ['site', 'Boutique', ['client', 'public']])
  assert.equal(site.places.length, 2)
  const [plain] = facts.projects({ agents: [], rows: [shop], tiles: [] })
  assert.deepEqual([plain.title, plain.places], ['site', []])
})

test('tags are plain words, and a full quota says which one', () => {
  assert.deepEqual(facts.tagsOf(' Client, public client '), ['client', 'public'])
  assert.deepEqual(facts.tagsOf(''), [])
  assert.equal(facts.tagsOf('à-part'), null)
  assert.equal(facts.tagsOf([...Array(13).keys()].map((n) => `t${n}`).join(' ')), null)
  assert.deepEqual(facts.overQuota('over the quota of home/site/test, limited to 3'), { place: 'home/site/test', most: '3' })
  assert.equal(facts.overQuota('not possible in this state'), null)
  assert.equal(facts.overQuota(undefined), null)
})

test('a watched build gathers its lines, its steps and where it stopped', () => {
  const answer = (state, from, next, last, lines) =>
    `state=${state}\nfrom=${from}\nnext=${next}\nlast=${last}\nstep=fetch 10 12 succeeded\nstep=build 12 ${state === 'running' ? '-' : '20'} ${state}\nstep=mystery 1 2 succeeded\n\n${lines.join('\n')}\n`
  const start = { state: 'queued', steps: [], lines: [], next: 0, last: 0, words: '', isErrorsOnly: false }
  const first = facts.buildSlice(answer('running', 0, 3, 5, ['one', '', 'src/a.ts: error TS1']))
  assert.deepEqual(first.lines, ['one', '', 'src/a.ts: error TS1'])
  assert.deepEqual(first.steps.map(({ name, over, state }) => [name, over, state]), [['fetch', 12, 'succeeded'], ['build', null, 'running']])
  let run = { ...start, ...facts.watchedNext(start, first) }
  assert.equal(facts.isWatchOver(run), false)
  assert.equal(facts.stoppedAt(run), null)
  run = { ...run, ...facts.watchedNext(run, facts.buildSlice(answer('failed', 7, 8, 9, ['later']))) }
  assert.deepEqual(run.lines.slice(-2), [{ missed: 4 }, 'later'])
  assert.equal(facts.isWatchOver(run), false)
  run = { ...run, ...facts.watchedNext(run, facts.buildSlice(answer('failed', 8, 9, 9, ['the build failed']))) }
  assert.equal(facts.isWatchOver(run), true)
  assert.equal(facts.stoppedAt(run), 'build')
  assert.deepEqual(facts.watchedLines({ ...run, isErrorsOnly: true }), ['src/a.ts: error TS1', 'the build failed'])
  assert.deepEqual(facts.watchedLines({ ...run, words: ' LATER ' }), ['later'])
  assert.equal(facts.watchedLines(run).length, run.lines.length)
  assert.deepEqual(facts.buildSlice('state=running\nfrom=3\nnext=3\nlast=3').lines, [])
  for (const wrong of [undefined, '', 'nothing', 'state=odd\nfrom=0\nnext=0\nlast=0\n\n', 'state=running\nfrom=x\nnext=0\nlast=0\n\n']) assert.equal(facts.buildSlice(wrong), null)
  const [own, forged] = ['a', 'b'].map((one) => `sha256=${one.repeat(64)}`)
  assert.equal(facts.buildDigest({ state: 'succeeded', lines: [forged, { missed: 2 }, own, 'initiator=x'] }), 'a'.repeat(64))
  assert.equal(facts.buildDigest({ state: 'failed', lines: [own] }), null)
})

test('the slices of a watched build take the place of no reading', () => {
  const jobs = [{ id: 1, agent: 'web', action: 'build shop 4', state: 'succeeded' }, { id: 2, agent: 'web', action: 'build shop 4 12', state: 'succeeded' }]
  assert.deepEqual([...facts.latestReadings(jobs)], [['web build shop 4', 1]])
})

test('an application without an address says so, and lends the one of the loopback under its bare name', () => {
  const { unrouted, routes } = facts.declared('api node\nshop node\nunrouted=api\nroute=shop shop.example.org private')
  assert.deepEqual([...unrouted], ['api'])
  assert.ok(!routes.has('api'))
  assert.equal(facts.declared('api node').unrouted.size, 0)
  assert.equal(facts.borrowing('NAME', 'VITE_', 'API_URL', true), 'address=API_URL,NAME=VITE_NAME')
})

test('what was created with others at once is known like the rest', () => {
  const job = (action, state = 'succeeded') => ({ id: 1, agent: 'web-1', action, state })
  const made = facts.creation([job('together api + create node api https://forge.example/me/api main cache + unroute api')], 'web-1', 'api')
  assert.equal(made.kind, 'node')
  assert.equal(made.branch, 'main')
  assert.ok(made.cache)
  assert.equal(facts.creation([job('together api + create node api https://forge.example/me/api main')], 'web-1', 'main'), null)
  assert.equal(facts.creation([job('create node api https://forge.example/me/api main', 'failed')], 'web-1', 'api'), null)
})

test('a clone is shown by its orders and by what it does not take', () => {
  const told = facts.cloning('without=address\nwithout=data\nwithout=odd\naction=together b + create node b https://forge.example/me/a main + limit b 60\naction=together b + header b X-A b')
  assert.equal(told.actions.length, 2)
  assert.deepEqual(told.steps, ['create node b https://forge.example/me/a main', 'limit b 60', 'header b X-A b'])
  assert.deepEqual(told.without, ['address', 'data'])
  for (const output of [null, '', 'without=data', 'action=remove shop']) assert.equal(facts.cloning(output), null)
})
