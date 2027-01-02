import assert from 'node:assert/strict'
import { test } from 'node:test'
import { messages } from '../i18n.mjs'
import { TEMPLATES } from '../templates.mjs'
import { wizard } from '../wizard.mjs'

class MockElement {
  constructor(tag, text = '') {
    Object.assign(this, { tag, text: text ?? '', children: [], listeners: {}, attributes: {}, open: false })
  }
  append(...children) { this.children.push(...children) }
  replaceChildren(...children) { this.children = children }
  setAttribute(name, value) { this.attributes[name] = value }
  addEventListener(name, listener) { this.listeners[name] = listener }
  querySelector() { return null }
  showModal() { this.open = true }
  close() { this.open = false }
  all() { return [this, ...this.children.flatMap((child) => child.all())] }
}

const element = (tag, text) => new MockElement(tag, text)
const button = (text, press) => Object.assign(new MockElement('button', text), { press })
const mockAgents = [{ agent: 'web-1', online: true, place: { project: 'shop', environment: 'production' } }]

function open(kind, template, opened) {
  const dialog = new MockElement('dialog')
  const answer = wizard({ t: (word) => word, element, button, dialog, agents: mockAgents, kind, template, opened })
  const names = () => dialog.all().map((one) => one.name).filter(Boolean)
  const press = (text) => dialog.all().find((one) => one.press && one.text === text).press()
  const fill = (values) => {
    for (const one of dialog.all()) if (one.name in values) one.listeners.input.call(Object.assign(one, { value: values[one.name] }))
  }
  const submit = () => dialog.children[0].listeners.submit({ preventDefault() {} })
  const shows = (text) => dialog.all().some((one) => one.text === text)
  return { answer, shows, names, press, fill, submit }
}

test('choosing what to create shows its own fields', () => {
  const { names, press } = open()
  assert.deepEqual(names(), ['source', 'branch'])
  press('dockerfile')
  assert.deepEqual(names(), ['source', 'branch', 'innerPort', 'dataPath'])
  press('compose')
  assert.deepEqual(names(), ['source', 'branch', 'entry', 'innerPort'])
  press('image')
  assert.deepEqual(names(), ['imageName', 'innerPort', 'dataPath', 'memory'])
  press('database')
  assert.deepEqual(names(), ['engine'])
})

test('a database is made by the engine chosen', async () => {
  const { answer, press, fill, submit } = open()
  press('database')
  fill({ engine: 'mariadb' })
  submit()
  fill({ name: 'ledger' })
  submit()
  submit()
  submit()
  assert.deepEqual(await answer, { agent: 'web-1', action: 'create database ledger mariadb' })
})

test('a Dockerfile goes from the first step to its action', async () => {
  const { answer, names, press, fill, submit } = open()
  press('dockerfile')
  submit()
  assert.deepEqual(names(), ['source', 'branch', 'innerPort', 'dataPath'])
  fill({ source: 'https://forge.example/me/shop', innerPort: '3000', dataPath: '/data' })
  submit()
  fill({ name: 'shop' })
  submit()
  submit()
  submit()
  assert.deepEqual(await answer, { agent: 'web-1', action: 'create dockerfile shop https://forge.example/me/shop main 3000 /data' })
})

test('a Compose file says which service answers', async () => {
  const { answer, press, fill, submit } = open('compose')
  press('compose')
  fill({ source: 'https://forge.example/me/stack', entry: '-x', innerPort: '3000' })
  submit()
  fill({ entry: 'front' })
  submit()
  fill({ name: 'stack' })
  submit()
  submit()
  submit()
  assert.deepEqual(await answer, { agent: 'web-1', action: 'create compose stack https://forge.example/me/stack main front 3000' })
})

test('code pushed from a computer needs no address', async () => {
  const { answer, names, press, fill, submit } = open()
  press('fromPush')
  assert.deepEqual(names(), ['branch'])
  press('fromForge')
  assert.deepEqual(names(), ['source', 'branch'])
  press('fromPush')
  submit()
  fill({ name: 'blog' })
  submit()
  submit()
  submit()
  assert.deepEqual(await answer, { agent: 'web-1', action: 'create site blog push main' })
})

test('a template is installed by its name and its place alone', async () => {
  for (const template of TEMPLATES) {
    const { answer, names, submit } = open('image', template)
    assert.deepEqual(names(), ['name'])
    submit()
    submit()
    submit()
    const { action } = await answer
    assert.equal(action, ['create image', template.name, template.image, template.port, template.data, template.memory ? `memory=${template.memory}` : null].filter(Boolean).join(' '))
  }
})

test('a template says who gets in before it is installed', () => {
  const { shows, submit } = open('image', TEMPLATES[0])
  submit()
  submit()
  assert.ok(shows(TEMPLATES[0].access))
  assert.ok(shows('512 MiB'))
})

test('the templates have names of their own and a version said in full', () => {
  assert.equal(new Set(TEMPLATES.map((one) => one.name)).size, TEMPLATES.length)
  for (const one of TEMPLATES) {
    assert.match(one.name, /^[a-z][a-z0-9-]{0,18}$/)
    assert.match(one.image, /^(docker\.io|ghcr\.io)\/[a-z0-9._-]+\/[a-z0-9._-]+:v?\d+(\.\d+)+$/)
    for (const words of [messages.fr, messages.en]) assert.ok(words[one.use] && words[one.access], one.name)
  }
})

test('an application that needs more memory asks for it, the others do not', async () => {
  const { MEMORIES, creationText } = await import('../views.mjs')
  const image = { kind: 'image', name: 'tables', imageName: 'docker.io/me/tables:1', innerPort: '8080', dataPath: '/data' }
  assert.equal(creationText({ ...image, memory: '1024' }), 'create image tables docker.io/me/tables:1 8080 /data memory=1024')
  assert.equal(creationText({ ...image, memory: '512' }), 'create image tables docker.io/me/tables:1 8080 /data')
  for (const one of TEMPLATES) assert.ok(one.memory === undefined || MEMORIES.slice(1).includes(one.memory), one.name)
  const { shows, submit } = open('image', TEMPLATES.find((one) => one.memory))
  submit()
  submit()
  assert.ok(shows('1024 MiB'))
})

test('who may open an application is asked, and never chosen beforehand', async () => {
  const until = ({ fill, submit }) => {
    fill({ source: 'https://forge.example/me/blog' })
    submit()
    fill({ name: 'blog' })
    submit()
  }
  const first = open('site', null, ['web-1'])
  until(first)
  first.submit()
  assert.ok(first.names().includes('agent') && !first.names().includes('address'))
  first.press('reach_public')
  first.fill({ address: 'nowhere' })
  first.submit()
  assert.ok(first.shows('badAddress'))
  first.fill({ address: 'www.example.org' })
  first.submit()
  assert.ok(first.shows('reach_public · www.example.org'))
  first.submit()
  assert.deepEqual(await first.answer, { agent: 'web-1', action: 'create site blog https://forge.example/me/blog main', route: 'route blog www.example.org public' })

  const second = open('site', null, ['web-1'])
  until(second)
  second.press('reach_private')
  second.submit()
  second.submit()
  assert.equal((await second.answer).route, undefined)

  const closed = open('site', null, [])
  until(closed)
  assert.ok(closed.shows('publicOff') && !closed.shows('reach_public'))
})
