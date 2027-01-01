import assert from 'node:assert/strict'
import { test } from 'node:test'
import { isValue, isVariable, seal, toBytes, toText } from '../seal.mjs'

const CURVE = { name: 'ECDH', namedCurve: 'P-256' }

async function mockHost() {
  const pair = await crypto.subtle.generateKey(CURVE, true, ['deriveBits'])
  return toText(new Uint8Array(await crypto.subtle.exportKey('raw', pair.publicKey)))
}

test('a sealed value is one word that holds nothing readable', async () => {
  const host = await mockHost()
  const sealed = await seal(host, 'shop', 'TOKEN', 'canary')
  assert.match(sealed, /^[A-Za-z0-9_-]+$/)
  assert.equal(toBytes(sealed).length, 65 + 'canary'.length + 16)
  assert.ok(!Buffer.from(toBytes(sealed)).includes('canary'))
  assert.notEqual(sealed, await seal(host, 'shop', 'TOKEN', 'canary'))
  await assert.rejects(seal('AAAA', 'shop', 'TOKEN', 'canary'))
})

test('names and values the host refuses are refused before being sent', () => {
  assert.ok(['TOKEN', '_a', 'DATABASE_URL_2'].every(isVariable))
  assert.ok(!['', '1A', 'A-B', 'PORT', 'PATH', 'COMPOSE_FILE', 'A'.repeat(65)].some(isVariable))
  assert.ok(['', 'a b', "it's", 'é'].every(isValue))
  assert.ok(!['a\nb', ' a', 'a\t', 'a'.repeat(2049)].some(isValue))
})
