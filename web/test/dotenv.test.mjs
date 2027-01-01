import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readDotenv } from '../dotenv.mjs'

test('a .env file is read as it is usually written', () => {
  const text = `\uFEFF# a comment\nA=one\r\nexport B = "two words" # why\n\nC='it has # inside'\nD=\nE=a#b\nF=https://x.test/?a=1&b=2 # note\nG=$A\nPORT=3000\nDOCKER_HOST=x`
  const { entries, left, problems, isTooLarge } = readDotenv(text, ['A'])
  assert.deepEqual(entries.map(({ name, value }) => [name, value]), [['A', 'one'], ['B', 'two words'], ['C', 'it has # inside'], ['D', ''], ['E', 'a#b'], ['F', 'https://x.test/?a=1&b=2'], ['G', '$A']])
  assert.deepEqual(entries.filter((one) => !one.isNew).map((one) => one.name), ['A'])
  assert.deepEqual([left, problems, isTooLarge], [['PORT', 'DOCKER_HOST'], [], false])
})

test('what is not understood is told by its line, never by what it holds', () => {
  const { problems } = readDotenv('A=1\ncanary secret\nB="open\nC="x" canary\nA=2\n1X=canary\nD=' + 'a'.repeat(2049))
  assert.deepEqual(problems, [
    { line: 2, name: null, reason: 'notUnderstood' },
    { line: 3, name: 'B', reason: 'notUnderstood' },
    { line: 4, name: 'C', reason: 'notUnderstood' },
    { line: 5, name: 'A', reason: 'twice' },
    { line: 6, name: null, reason: 'notUnderstood' },
    { line: 7, name: 'D', reason: 'notAccepted' },
  ])
  assert.ok(!JSON.stringify(problems).includes('canary'))
})

test('what the host would not take at once is known before sending', () => {
  const lines = (count, size) => Array.from({ length: count }, (_, at) => `V${at}=${'x'.repeat(size)}`).join('\n')
  assert.equal(readDotenv(lines(64, 60)).isTooLarge, false)
  assert.equal(readDotenv(lines(65, 1)).isTooLarge, true)
  assert.equal(readDotenv(lines(3, 1500)).isTooLarge, true)
  assert.deepEqual(readDotenv('').entries, [])
})
