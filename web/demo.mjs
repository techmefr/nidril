// Invented data for looking at the screens without a controller: nothing here
// reaches any machine, and every change is refused.
const place = { organisation: 'exemple', project: 'site', environment: 'production' }

const NOW = Math.floor(Date.now() / 1000)

const DATA = {
  services: [
    { name: 'Blog', url: 'https://blog.example', project: 'Publication' },
    { name: 'Contenus', url: 'https://cms.example', project: 'Publication' },
    { name: 'Boîte à outils', url: 'https://tools.example', project: 'Publication' },
    { name: 'Fichiers', url: 'https://files.example', project: 'Services personnels' },
    { name: 'Mots de passe', url: 'https://vault.example', project: 'Services personnels' },
    { name: 'Essais', url: 'https://lab.example', project: 'Laboratoire' },
  ],
  me: { principal: 'demo' },
  agents: [
    {
      agent: 'web-1',
      seen_at: NOW,
      online: true,
      inventory: { os: 'linux', arch: 'x86_64', load: '0.42', memory_kb: '8000000', memory_free_kb: '5200000', disk_free_percent: '63', failed_units: 'postgresql' },
      place,
    },
    {
      agent: 'web-2',
      seen_at: NOW,
      online: true,
      inventory: { os: 'linux', arch: 'x86_64', load: '1.10', memory_kb: '16000000', memory_free_kb: '6400000', disk_free_percent: '38', failed_units: 'none' },
      place: { organisation: 'exemple', project: 'site', environment: 'preview' },
    },
    {
      agent: 'raspberry',
      seen_at: NOW - 86400,
      online: false,
      inventory: { os: 'linux', arch: 'aarch64', load: '0.05', memory_kb: '1000000', memory_free_kb: '600000', disk_free_percent: '81' },
      place: null,
    },
  ],
  jobs: [
    { id: 4, agent: 'web-2', action: 'status shop', key: 'd', state: 'running' },
    { id: 3, agent: 'web-1', action: 'status blog', key: 'c', state: 'queued' },
    { id: 2, agent: 'web-1', action: 'rollback blog ' + 'a'.repeat(40), key: 'b', state: 'unknown' },
    { id: 1, agent: 'web-1', action: 'diagnose', key: 'a', state: 'succeeded' },
  ],
  job: { id: 1, agent: 'web-1', action: 'diagnose', key: 'a', state: 'succeeded', output: 'os=linux arch=x86_64', cancel_requested: false },
  rules: [{ principal: 'demo', effect: 'allow', verb: 'read', organisation: 'exemple' }],
  audit: [{ at: NOW, actor: 'demo', verb: 'read', target: 'web-1', resource: 'blog', reference: 'c', allowed: true }],
}

export async function demo(name) {
  if (name in DATA) return structuredClone(DATA[name])
  throw Object.assign(new Error('403'), { status: 403 })
}
