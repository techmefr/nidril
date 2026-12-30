const OPENING = { deploy_requested: 'deploy', rollback_requested: 'rollback' }
const CLOSING = {
  deploy_activated: ['deploy', 'succeeded'],
  stage_failed: ['deploy', 'failed'],
  rollback_activated: ['rollback', 'restored'],
}
const WEEK = 7 * 24 * 3600

function deploymentsOf({ name, current, events }) {
  const rows = []
  const open = new Map()
  for (const { at, action, revision } of events) {
    if (OPENING[action]) {
      const row = {
        application: name,
        revision,
        kind: OPENING[action],
        state: 'unconfirmed',
        at,
        duration: null,
        live: false,
      }
      rows.push(row)
      open.set(`${row.kind} ${revision}`, row)
      continue
    }
    const closing = CLOSING[action]
    if (!closing) continue
    const [kind, state] = closing
    const row = open.get(`${kind} ${revision}`)
    if (!row) continue
    row.state = state
    row.duration = at - row.at
    open.delete(`${kind} ${revision}`)
  }
  const live = rows.findLast(
    (row) => row.revision === current && row.state !== 'failed' && row.state !== 'unconfirmed',
  )
  if (live) live.live = true
  return rows
}

export function deployments(report) {
  return report.applications.flatMap(deploymentsOf).sort((a, b) => b.at - a.at)
}

export function summary(rows, now) {
  const recent = rows.filter((row) => now - row.at <= WEEK)
  const count = (state) => recent.filter((row) => row.state === state).length
  const timed = recent.filter((row) => row.duration !== null)
  const total = timed.reduce((sum, row) => sum + row.duration, 0)
  return {
    succeeded: count('succeeded'),
    unconfirmed: count('unconfirmed'),
    restored: count('restored'),
    failed: count('failed'),
    averageDuration: timed.length ? Math.round(total / timed.length) : null,
  }
}

export function filterRows(rows, query, state) {
  const wanted = query.trim().toLowerCase()
  return rows.filter(
    (row) =>
      (state === 'all' || row.state === state) &&
      (!wanted || row.application.includes(wanted) || row.revision.startsWith(wanted)),
  )
}
