import assert from 'node:assert/strict'
import test from 'node:test'
import { found, opens, step } from '../palette.mjs'

test('the palette filters its entries by label', () => {
  const entries = [{ label: 'Machines' }, { label: 'Journal' }]
  assert.deepEqual(found(entries, 'jour'), [{ label: 'Journal' }])
  assert.equal(found(entries, '').length, 2)
})

test('the arrows go round the list', () => {
  assert.equal(step(1, 'ArrowDown', 2), 0)
  assert.equal(step(0, 'ArrowUp', 2), 1)
  assert.equal(step(0, 'ArrowDown', 0), 0)
})

test('a key opens the palette only outside fields, dialogs and browser shortcuts', () => {
  assert.equal(opens({ key: '/' }, 'BODY', false), 'all')
  assert.equal(opens({ key: 'A' }, 'BODY', false), 'alerts')
  assert.equal(opens({ key: 'p' }, 'BODY', false), 'prefs')
  assert.equal(opens({ key: 'a' }, 'BODY', false), 'alerts')
  assert.equal(opens({ key: 'c' }, 'BODY', false), 'create')
  assert.equal(opens({ key: 'c', ctrlKey: true }, 'BODY', false), null)
  assert.equal(opens({ key: '/' }, 'INPUT', false), null)
  assert.equal(opens({ key: 'p' }, 'BODY', true), null)
  assert.equal(opens({ key: 'p', ctrlKey: true }, 'BODY', false), null)
  assert.equal(opens({ key: 'x' }, 'BODY', false), null)
})
