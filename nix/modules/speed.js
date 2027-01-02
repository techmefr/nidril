// Says once, when the page is left, how fast it showed: three numbers, and
// neither the page nor the visitor.
(() => {
  const SETTLED = 1000
  const LONGEST_WINDOW = 5000
  const GESTURES_PER_OUTLIER = 50
  const KEPT_GESTURES = 10
  const SHORTEST_GESTURE = 16
  const THOUSANDTHS = 1000
  const known = globalThis.PerformanceObserver?.supportedEntryTypes ?? []
  const observers = []
  let hiddenAt = document.visibilityState === 'hidden' ? 0 : Infinity
  let main = null
  let moved = known.includes('layout-shift') ? 0 : null
  let group = { start: 0, last: -Infinity, sum: 0 }
  let gestures = new Map()
  let gestureCount = 0
  let lastGesture = 0
  let isTold = false

  const watch = (type, take, options) => {
    if (!known.includes(type)) return
    const observer = new PerformanceObserver((list) => list.getEntries().forEach(take))
    observer.observe({ type, buffered: true, ...options })
    observers.push([observer, take])
  }

  watch('largest-contentful-paint', ({ startTime }) => {
    if (startTime < hiddenAt) main = startTime
  })

  watch('layout-shift', ({ startTime, value, hadRecentInput }) => {
    if (hadRecentInput) return
    const isSameGroup = startTime - group.last < SETTLED && startTime - group.start < LONGEST_WINDOW
    group = isSameGroup ? { ...group, last: startTime, sum: group.sum + value } : { start: startTime, last: startTime, sum: value }
    moved = Math.max(moved, group.sum)
  })

  watch('event', ({ interactionId, duration }) => {
    if (!interactionId) return
    if (interactionId > lastGesture) {
      lastGesture = interactionId
      gestureCount += 1
    }
    gestures.set(interactionId, Math.max(gestures.get(interactionId) ?? 0, duration))
    if (gestures.size > KEPT_GESTURES) gestures = new Map([...gestures].sort(([, one], [, other]) => other - one).slice(0, KEPT_GESTURES))
  }, { durationThreshold: SHORTEST_GESTURE })

  const gesture = () => {
    const slowest = [...gestures.values()].sort((one, other) => other - one)
    return slowest[Math.min(slowest.length - 1, Math.floor(gestureCount / GESTURES_PER_OUTLIER))] ?? null
  }

  const tell = () => {
    if (isTold) return
    for (const [observer, take] of observers) observer.takeRecords().forEach(take)
    const values = { lcp: main, inp: gesture(), cls: moved === null ? null : moved * THOUSANDTHS }
    const measured = Object.entries(values).filter(([, value]) => value !== null).map(([name, value]) => [name, Math.round(value)])
    if (main === null || measured.length === 0) return
    isTold = true
    fetch(`/_nidril/speed?${new URLSearchParams(measured)}`, { keepalive: true, cache: 'no-store' }).catch(() => {})
  }

  addEventListener('visibilitychange', () => {
    if (document.visibilityState !== 'hidden') return
    tell()
    hiddenAt = Math.min(hiddenAt, performance.now())
  }, true)
  addEventListener('pagehide', tell, true)
})()
