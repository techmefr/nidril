// A value sealed in the browser for one host, one application and one name.
// The same as crates/nidril-variables/src/seal.rs, which opens it on the host.

const LABEL = 'nidril variable v1'
const CURVE = { name: 'ECDH', namedCurve: 'P-256' }
const SECRET_BITS = 256
const KEY_BYTES = 32
const NONCE_BYTES = 12
const BITS = 8
const MAX_BYTES = 2048

const RESERVED = /^(PORT|HOME|PATH|COMPOSE_.*|DOCKER_.*|PODMAN_.*)$/

export const isVariable = (name) => /^[A-Za-z_][A-Za-z0-9_]{0,63}$/.test(name) && !RESERVED.test(name)

export function isValue(value) {
  const hasControl = /\p{Cc}/u.test(value)
  return !hasControl && value.trim() === value && new TextEncoder().encode(value).length <= MAX_BYTES
}

export function toText(bytes) {
  const letters = Array.from(bytes, (byte) => String.fromCharCode(byte)).join('')
  return btoa(letters).replaceAll('+', '-').replaceAll('/', '_').replaceAll('=', '')
}

export function toBytes(text) {
  const letters = atob(text.replaceAll('-', '+').replaceAll('_', '/'))
  return Uint8Array.from(letters, (letter) => letter.charCodeAt(0))
}

const joined = (...parts) => Uint8Array.from(parts.flatMap((part) => [...part]))

export async function seal(host, application, name, value) {
  const hostBytes = toBytes(host)
  const hostKey = await crypto.subtle.importKey('raw', hostBytes, CURVE, false, [])
  const own = await crypto.subtle.generateKey(CURVE, false, ['deriveBits'])
  const once = new Uint8Array(await crypto.subtle.exportKey('raw', own.publicKey))
  const secret = await crypto.subtle.deriveBits({ name: 'ECDH', public: hostKey }, own.privateKey, SECRET_BITS)
  const text = new TextEncoder()
  const info = joined(text.encode(`${LABEL}\n${application}\n${name}\n`), once, hostBytes)
  const source = await crypto.subtle.importKey('raw', secret, 'HKDF', false, ['deriveBits'])
  const derivation = { name: 'HKDF', hash: 'SHA-256', salt: new Uint8Array(), info }
  const derived = await crypto.subtle.deriveBits(derivation, source, (KEY_BYTES + NONCE_BYTES) * BITS)
  const key = await crypto.subtle.importKey('raw', derived.slice(0, KEY_BYTES), 'AES-GCM', false, ['encrypt'])
  const body = await crypto.subtle.encrypt({ name: 'AES-GCM', iv: derived.slice(KEY_BYTES) }, key, text.encode(value))
  return toText(joined(once, new Uint8Array(body)))
}
