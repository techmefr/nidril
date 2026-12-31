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

test('a slash opens the palette only outside fields and dialogs', () => {
  assert.equal(opens('/', 'BODY', false), true)
  assert.equal(opens('/', 'INPUT', false), false)
  assert.equal(opens('/', 'BODY', true), false)
  assert.equal(opens('a', 'BODY', false), false)
})
