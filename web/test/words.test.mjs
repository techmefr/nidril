import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'
import { test } from 'node:test'
import { messages } from '../i18n.mjs'

const LOCALES = ['de', 'es', 'it', 'pt', 'ja', 'ko', 'zh', 'ar']

test('every word a screen shows is written, in every language', async () => {
  const sources = await Promise.all(['screens', 'app', 'wizard'].map((name) => readFile(new URL(`../${name}.mjs`, import.meta.url), 'utf8')))
  const text = sources.join('\n')
  const said = [...text.matchAll(/\bt\('([A-Za-z_]+)'\)/g)].map(([, key]) => key)
  const heads = [...text.matchAll(/table\([^[\n]*\[([^\]]*)\]/g)].flatMap(([, list]) => [...list.matchAll(/'([A-Za-z_]+)'/g)].map(([, key]) => key))
  assert.ok(said.length > 100 && heads.length > 50)
  const wanted = [...new Set([...said, ...heads])]
  for (const [language, words] of Object.entries(messages)) assert.deepEqual(wanted.filter((key) => !(key in words)), [], language)
  for (const language of LOCALES) {
    const words = (await import(`../locales/${language}.mjs`)).default
    assert.deepEqual(wanted.filter((key) => !(key in words)), [], language)
  }
})
