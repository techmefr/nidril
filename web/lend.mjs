// What a database keeps of a password drawn here. The password itself never
// leaves this page: neither the controller nor the host sees it.

const SALT_BYTES = 16
const ROUNDS = 4096
const DIGEST_BITS = 256

export const SOCKETS = { postgresql: '/run/postgresql/.s.PGSQL.5432', mariadb: '/run/mysqld/mysqld.sock' }
// Not the usual ports: a database may already run on the computer.
export const PORTS = { postgresql: 15432, mariadb: 13306 }

const inBase64 = (bytes) => btoa(String.fromCharCode(...new Uint8Array(bytes)))
const bytesOf = (text) => new TextEncoder().encode(text)

async function signed(key, text) {
  const own = await crypto.subtle.importKey('raw', key, { name: 'HMAC', hash: 'SHA-256' }, false, ['sign'])
  return crypto.subtle.sign('HMAC', own, bytesOf(text))
}

async function scram(password, salt) {
  const source = await crypto.subtle.importKey('raw', bytesOf(password), 'PBKDF2', false, ['deriveBits'])
  const salted = await crypto.subtle.deriveBits({ name: 'PBKDF2', hash: 'SHA-256', salt, iterations: ROUNDS }, source, DIGEST_BITS)
  const stored = await crypto.subtle.digest('SHA-256', await signed(salted, 'Client Key'))
  const server = await signed(salted, 'Server Key')
  return `SCRAM-SHA-256$${ROUNDS}:${inBase64(salt)}$${inBase64(stored)}:${inBase64(server)}`
}

async function native(password) {
  const once = await crypto.subtle.digest('SHA-1', bytesOf(password))
  const twice = new Uint8Array(await crypto.subtle.digest('SHA-1', once))
  return `*${[...twice].map((byte) => byte.toString(16).padStart(2, '0')).join('').toUpperCase()}`
}

export function digestFor(engine, password, salt = crypto.getRandomValues(new Uint8Array(SALT_BYTES))) {
  return engine === 'mariadb' ? native(password) : scram(password, salt)
}
