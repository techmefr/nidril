import assert from 'node:assert/strict'
import test from 'node:test'
import { digestFor } from '../lend.mjs'
import * as facts from '../facts.mjs'

test('a digest is the one the database would have made', async () => {
  const salt = Uint8Array.from(Buffer.from('W22ZaJ0SNY7soEsUEjb6gQ==', 'base64'))
  assert.equal(await digestFor('postgresql', 'pencil', salt), 'SCRAM-SHA-256$4096:W22ZaJ0SNY7soEsUEjb6gQ==$WG5d8oPm3OtcPnkdi4Uo7BkeZkBFzpcXkuLmtbsT4qY=:wfPLwcE6nTWhTAmQ7tl2KeoiWGPlZqQxSrmfPwDl2dU=')
  assert.equal(await digestFor('mariadb', 'password'), '*2470C0C06DEE42FD1618BB99005ADCA2EC9D1E19')
  assert.notEqual(await digestFor('postgresql', 'pencil'), await digestFor('postgresql', 'pencil'))
})

test('a database is open until its time, and the newest event comes first', () => {
  const text = ['database my-shop postgresql nidril-guest-my_shop my_shop', 'database blog mariadb nidril-guest-blog blog', 'open my-shop read 100 200', 'opened my-shop read 100 200', 'closed blog write 150 expired', 'loaded blog 90 old.sql', 'dump old.sql 12 80', 'dump new.sql 15 95', 'load blog old.sql failed 91 blog is not empty', 'odd'].join('\n')
  const told = facts.databases(text, 150)
  assert.deepEqual(told.databases[0], { name: 'my-shop', engine: 'postgresql', user: 'nidril-guest-my_shop', own: 'my_shop', open: { mode: 'read', until: 200 } })
  assert.equal(told.databases[1].open, null)
  assert.equal(facts.databases(text, 200).databases[0].open, null)
  assert.deepEqual(told.dumps.map((one) => one.name), ['new.sql', 'old.sql'])
  assert.deepEqual(told.load, { name: 'blog', file: 'old.sql', state: 'failed', at: 91, said: 'blog is not empty' })
  assert.deepEqual(told.done.map((one) => one.kind), ['expired', 'opened', 'loaded'])
  assert.equal(facts.databases('', 1), null)
})
