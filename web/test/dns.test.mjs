import assert from 'node:assert/strict'
import test from 'node:test'
import * as facts from '../facts.mjs'

test('an address tells where it points, where it should, and whether it can go back', () => {
  const text = ['zone example.org ovh read 100', 'zone example.net cloudflare unset 100', 'zone odd.org ovh maybe 100', 'address www.example.org elsewhere 0123456789abcdef example.org own CNAME=old.example.com A=192.0.2.10,AAAA=2001:db8::10 back', 'address new.example.org missing 1123456789abcdef example.org none - A=192.0.2.10 -', 'address cut.example.org right', 'pointed www.example.org 90'].join('\n')
  const told = facts.dns(text)
  assert.deepEqual(told.zones.map((one) => [one.name, one.state]), [['example.org', 'read'], ['example.net', 'unset']])
  assert.deepEqual(told.addresses[0], { name: 'www.example.org', state: 'elsewhere', mark: '0123456789abcdef', zone: 'example.org', isWild: false, now: ['CNAME old.example.com'], want: ['A 192.0.2.10', 'AAAA 2001:db8::10'], canGoBack: true })
  assert.deepEqual(told.addresses[1].now, [])
  assert.equal(told.addresses.length, 2)
  assert.deepEqual(facts.dns(null), { zones: [], addresses: [] })
})

test('the zones are read only on a host that holds some', () => {
  assert.ok(facts.measures('web-1', 'changes=rollback,point\ndns=on').some((one) => one.action === 'dns'))
  assert.ok(!facts.measures('web-1', 'changes=rollback').some((one) => one.action === 'dns'))
})
