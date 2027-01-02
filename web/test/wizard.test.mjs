import assert from 'node:assert/strict'
import { test } from 'node:test'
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

function open(kind) {
  const dialog = new MockElement('dialog')
  const answer = wizard({ t: (word) => word, element, button, dialog, agents: mockAgents, kind })
  const names = () => dialog.all().map((one) => one.name).filter(Boolean)
  const press = (text) => dialog.all().find((one) => one.press && one.text === text).press()
  const fill = (values) => {
    for (const one of dialog.all()) if (one.name in values) one.listeners.input.call(Object.assign(one, { value: values[one.name] }))
  }
  const submit = () => dialog.children[0].listeners.submit({ preventDefault() {} })
  return { answer, names, press, fill, submit }
}

test('choosing what to create shows its own fields', () => {
  const { names, press } = open()
  assert.deepEqual(names(), ['source', 'branch'])
  press('dockerfile')
  assert.deepEqual(names(), ['source', 'branch', 'innerPort', 'dataPath'])
  press('compose')
  assert.deepEqual(names(), ['source', 'branch', 'entry', 'innerPort'])
  press('image')
  assert.deepEqual(names(), ['imageName', 'innerPort', 'dataPath'])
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
