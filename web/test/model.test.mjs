import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { messages } from '../i18n.mjs'
import { deployments, filterRows, summary } from '../model.mjs'

const A = 'a'.repeat(40)
const B = 'b'.repeat(40)
const event = (at, action, revision) => ({ at, action, revision })
const report = (events, current = A) => ({
  generatedAt: 1000,
  applications: [{ name: 'blog', current, previous: null, events }],
})

test('a request and its activation make one deployment with its duration', () => {
  const rows = deployments(report([event(10, 'deploy_requested', A), event(52, 'deploy_activated', A)]))
  assert.equal(rows.length, 1)
  assert.equal(rows[0].state, 'succeeded')
  assert.equal(rows[0].duration, 42)
  assert.equal(rows[0].live, true)
})

test('a request without an outcome is never shown as a success', () => {
  const [row] = deployments(report([event(10, 'deploy_requested', A)]))
  assert.equal(row.state, 'unconfirmed')
  assert.equal(row.duration, null)
  assert.equal(row.live, false)
})

test('failures and rollbacks keep their own state, newest first', () => {
  const rows = deployments(
    report([
      event(1, 'deploy_requested', A),
      event(2, 'deploy_activated', A),
      event(3, 'deploy_requested', B),
      event(4, 'stage_failed', B),
      event(5, 'rollback_requested', A),
      event(6, 'rollback_activated', A),
    ]),
  )
  assert.deepEqual(
    rows.map((row) => row.state),
    ['restored', 'failed', 'succeeded'],
  )
  assert.deepEqual(
    rows.map((row) => row.live),
    [true, false, false],
  )
})

test('the summary counts seven days and averages only what finished', () => {
  const rows = deployments(
    report([event(1, 'deploy_requested', A), event(11, 'deploy_activated', A), event(20, 'deploy_requested', B)]),
  )
  assert.deepEqual(summary(rows, 30), {
    succeeded: 1,
    unconfirmed: 1,
    restored: 0,
    failed: 0,
    averageDuration: 10,
  })
  assert.equal(summary(rows, 30 + 8 * 24 * 3600).succeeded, 0)
  assert.equal(summary([], 0).averageDuration, null)
})

test('search matches an application or the start of a revision', () => {
  const rows = deployments(report([event(1, 'deploy_requested', A)]))
  assert.equal(filterRows(rows, ' BLO ', 'all').length, 1)
  assert.equal(filterRows(rows, 'aaaa', 'all').length, 1)
  assert.equal(filterRows(rows, 'bbbb', 'all').length, 0)
  assert.equal(filterRows(rows, '', 'failed').length, 0)
})

test('both languages say the same things and the page asks for nothing else', () => {
  assert.deepEqual(Object.keys(messages.en), Object.keys(messages.fr))
  const page = readFileSync(new URL('../index.html', import.meta.url), 'utf8')
  for (const [, key] of page.matchAll(/data-i18n(?:-label)?="([^"]+)"/g)) {
    assert.ok(key in messages.fr, key)
  }
})
