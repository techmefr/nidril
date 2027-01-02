const KEPT = 'nidril-pinned'

function pinned() {
  try {
    const kept = JSON.parse(localStorage.getItem(KEPT))
    return new Set(Array.isArray(kept) ? kept : [])
  } catch {
    return new Set()
  }
}

function keep(names) {
  try {
    localStorage.setItem(KEPT, JSON.stringify([...names]))
  } catch {
    return
  }
}

function show(tile, isPinned) {
  tile.classList.toggle('pinned', isPinned)
  tile.querySelector('button').setAttribute('aria-pressed', String(isPinned))
}

for (const tile of document.querySelectorAll('[data-tile]')) {
  const name = tile.dataset.tile
  const button = tile.querySelector('button')
  button.hidden = false
  show(tile, pinned().has(name))
  button.addEventListener('click', () => {
    const names = pinned()
    const isPinned = !names.delete(name)
    if (isPinned) names.add(name)
    keep(names)
    show(tile, isPinned)
  })
}
