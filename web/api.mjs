const KEY = 'nidril-token'

// The console prints a link carrying its token in the fragment, which the
// browser never sends to a server; it is moved out of the address bar at once.
export function takeToken(location, history, storage) {
  const match = /^#token=([0-9a-f]+)$/.exec(location.hash)
  if (match) {
    storage.setItem(KEY, match[1])
    history.replaceState(null, '', `${location.pathname}#home`)
  }
  return storage.getItem(KEY)
}

async function reasonOf(answer) {
  try {
    return (await answer.json()).error ?? null
  } catch {
    return null
  }
}

export function client(token, fetch) {
  return async (name, body = {}) => {
    const answer = await fetch(`/api/${name}`, {
      method: 'POST',
      cache: 'no-store',
      headers: { 'Content-Type': 'application/json', 'X-Nidril-Token': token },
      body: JSON.stringify(body),
    })
    if (!answer.ok) throw Object.assign(new Error(String(answer.status)), { status: answer.status, reason: await reasonOf(answer) })
    return answer.json()
  }
}
