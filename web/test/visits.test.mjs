import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { runInNewContext } from 'node:vm'

const SCRIPT = readFileSync(new URL('../../nix/modules/visits.js', import.meta.url), 'utf8')

const browse = (pathname, referrer, then = []) => {
  const told = []
  const location = { pathname, hostname: 'shop.test' }
  const history = { pushState: (_, __, path) => (location.pathname = path), replaceState: () => {} }
  const document = { referrer, addEventListener: () => {} }
  runInNewContext(SCRIPT, { location, history, document, URL, addEventListener: () => {}, fetch: async (address) => told.push(address) })
  then.forEach((path) => history.pushState(null, '', path))
  return told
}

test('a page says its path and the site that led there, and nothing more', () => {
  assert.deepEqual(browse('/blog/10-things-to-do/', 'https://search.test/?q=private'), ['/_nidril/visit?p=/blog/10-things-to-do&r=search.test'])
  assert.deepEqual(browse('/', 'https://shop.test/a', ['/blog', '/blog', '/']), ['/_nidril/visit?p=/', '/_nidril/visit?p=/blog', '/_nidril/visit?p=/'])
})

test('what looks like a person, an order or a key is hidden', () => {
  const hidden = { '/orders/123456': '/orders/*', '/reset/9f3c1a7be04d22': '/reset/*', '/u/ana%40mail.test': '/u/*', '/x/3f2b8c1e-1111-4a5b-9c8d-0123456789ab': '/x/*', '/a b/c': '/*/c' }
  for (const [path, wanted] of Object.entries(hidden)) assert.deepEqual(browse(path, ''), [`/_nidril/visit?p=${wanted}`])
})
