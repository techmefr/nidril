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
      inventory: { os: 'linux', arch: 'x86_64', load: '0.42', cpus: '4', kernel: '6.12.8', version: '0.1.0', memory_kb: '8000000', memory_free_kb: '5200000', disk_free_percent: '63', failed_units: 'postgresql' },
      place,
    },
    {
      agent: 'web-2',
      seen_at: NOW,
      online: true,
      inventory: { os: 'linux', arch: 'x86_64', load: '1.10', cpus: '2', kernel: '6.12.8', version: '0.1.0', memory_kb: '16000000', memory_free_kb: '6400000', disk_free_percent: '38', failed_units: 'none' },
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
    { id: 35, agent: 'web-1', action: 'audit', key: 'ai', state: 'succeeded' },
    { id: 34, agent: 'web-1', action: 'requests', key: 'ah', state: 'succeeded' },
    { id: 33, agent: 'web-1', action: 'copies', key: 'ag', state: 'succeeded' },
    { id: 32, agent: 'web-1', action: 'pages', key: 'af', state: 'succeeded' },
    { id: 31, agent: 'web-1', action: 'stages', key: 'ae', state: 'succeeded' },
    { id: 30, agent: 'web-1', action: 'decisions', key: 'ad', state: 'succeeded' },
    { id: 29, agent: 'web-1', action: 'inspect nidril-job-shop-clean', key: 'ac', state: 'succeeded' },
    { id: 28, agent: 'web-1', action: 'previews', key: 'ab', state: 'succeeded' },
    { id: 27, agent: 'web-1', action: 'updates', key: 'aa', state: 'succeeded' },
    { id: 26, agent: 'web-1', action: 'blocked', key: 'z', state: 'succeeded' },
    { id: 22, agent: 'web-1', action: 'variables', key: 'v', state: 'succeeded' },
    { id: 21, agent: 'web-1', action: 'backups', key: 'u', state: 'succeeded' },
    { id: 20, agent: 'web-1', action: 'firewall', key: 't', state: 'succeeded' },
    { id: 19, agent: 'web-1', action: 'certificates', key: 's', state: 'succeeded' },
    { id: 25, agent: 'web-1', action: 'find nidril-app-shop refused', key: 'y', state: 'succeeded' },
    { id: 24, agent: 'web-1', action: 'signin', key: 'x', state: 'succeeded' },
    { id: 23, agent: 'web-1', action: 'metrics', key: 'w', state: 'succeeded' },
    { id: 18, agent: 'web-1', action: 'probes', key: 'r', state: 'succeeded' },
    { id: 17, agent: 'web-1', action: 'explanation shop', key: 'q', state: 'succeeded' },
    { id: 16, agent: 'web-1', action: 'vulnerabilities wiki', key: 'p', state: 'succeeded' },
    { id: 15, agent: 'web-1', action: 'vulnerabilities shop', key: 'o', state: 'succeeded' },
    { id: 14, agent: 'web-1', action: 'logs nidril-app-shop', key: 'n', state: 'succeeded' },
    { id: 13, agent: 'web-1', action: 'inspect nidril-app-shop', key: 'm', state: 'succeeded' },
    { id: 12, agent: 'web-1', action: 'inspect nginx', key: 'l', state: 'succeeded' },
    { id: 11, agent: 'web-1', action: 'status blog', key: 'k', state: 'succeeded' },
    { id: 10, agent: 'web-1', action: 'ports', key: 'j', state: 'succeeded' },
    { id: 9, agent: 'web-1', action: 'declared', key: 'i', state: 'succeeded' },
    { id: 8, agent: 'web-1', action: 'capabilities', key: 'h', state: 'succeeded' },
    { id: 7, agent: 'web-2', action: 'capabilities', key: 'g', state: 'succeeded' },
    { id: 6, agent: 'web-1', action: 'restart nidril-app-shop', key: 'f', state: 'succeeded' },
    { id: 5, agent: 'web-1', action: 'create node shop https://forge.example/demo/shop main database cache', key: 'e', state: 'succeeded' },
    { id: 4, agent: 'web-2', action: 'status shop', key: 'd', state: 'running' },
    { id: 3, agent: 'web-1', action: 'status blog', key: 'c', state: 'queued' },
    { id: 2, agent: 'web-1', action: 'rollback blog ' + 'a'.repeat(40), key: 'b', state: 'unknown' },
    { id: 1, agent: 'web-1', action: 'diagnose', key: 'a', state: 'succeeded' },
  ],
  job: { id: 1, agent: 'web-1', action: 'diagnose', key: 'a', state: 'succeeded', output: 'os=linux arch=x86_64', cancel_requested: false },
  rules: [{ principal: 'demo', effect: 'allow', verb: 'read', organisation: 'exemple' }],
  audit: [
    { at: NOW, actor: 'demo', verb: 'read', target: 'web-1', resource: 'blog', reference: 'c', allowed: true },
    { at: NOW - 600, actor: 'demo', verb: 'deploy', target: 'web-1', resource: 'nidril-app-shop', reference: 'f', allowed: true },
    { at: NOW - 3600, actor: 'demo', verb: 'deploy', target: 'web-1', resource: 'shop', reference: 'e', allowed: true },
  ],
  health: { version: '0.1.0', api: 1, status: 'degraded', agents: { online: 2, offline: 1 } },
}

const OUTPUTS = {
  7: 'applications=\nservices=nginx\nreads=status,logs,inspect,ports\nchanges=rollback\nmanaged=',
  8: 'applications=blog\nservices=nginx,nidril-app-shop,podman-wiki,nidril-scan,restic-backups-nidril,nidril-backup-trial\nreads=status,logs,inspect,ports\nchanges=rollback,create,update,remove,route,limit,refuse,previews,schedule,stages,pages,images,copies,share,join,follow,public,open\nmanaged=nidril-app-shop,podman-wiki,nidril-scan,restic-backups-nidril,nidril-backup-trial\nscanned=shop,wiki\nexplained=shop\ndecisions=on\nprobes=on\nfind=on\nsignin=on\nguard=on\nupdates=on\npreviews=on\nstages=on\npages=on\ncopies=on\nmetrics=on\nrequests=on\ncertificates=on\naudit=on\nfirewall=on\nbackups=on\nvariables=on',
  9: 'shop node\nwiki image\nnotes database\nprobes brick gatus\nmetrics brick prometheus\nlogs brick victorialogs\ncompany group\nshare=shop company\nsignin brick pocket-id\nguard brick fail2ban\nroute=shop shop.example.org public\njoin=wiki\nfollow=wiki\npreviews=shop\nstages=shop 10,50,100 60\npages=shop 60\ncopies=shop 600 / /blog /docs\nimages=shop 640,1200,1920 75 images.example.com\nschedule=shop clean daily\nschedule=shop digest weekly\nlimit=shop 120\nrefused=shop 203.0.113.9\nstatus=applied',
  35: `at=${NOW - 300}\npasswords bad sshd\nfirewall good -\nkeys bad 1:/var/lib/shop/secret\nclear good -\nage good 6\nrestart unknown -`,
  34: `at=${NOW}\nsince=${NOW - 86400}\nrecent shop 61 4\nday shop 11042 10105 612 242 83 734003200 180\nhours shop 210,160,90,60,40,35,70,180,420,610,700,742,690,655,702,731,760,810,842,901,870,640,520,604\nerrors shop 0,0,0,0,0,0,0,0,0,2,0,1,0,0,0,0,0,0,3,0,0,12,48,17\nrecent wiki 2 0\nday wiki 312 290 10 12 0 9437184 45\nhours wiki 0,0,0,0,0,0,0,4,21,30,28,19,25,31,22,18,20,24,19,17,14,10,8,2\nerrors wiki ${Array(24).fill(0)}`,
  33: `shop state=failing seconds=600 made=84 failing=1 at=${NOW} page=/blog/news status=502 since=${NOW - 240}`,
  32: `shop state=kept release=${'a'.repeat(40)} until=${NOW + 2400} health=good minutes=60 at=${NOW}`,
  31: `shop state=open release=${'c'.repeat(40)} previous=${'b'.repeat(40)} share=10 then=50 since=${NOW - 1200} held=none live=1840,3,42,180 next=207,0,38,165 steps=10,50,100 minutes=60 at=${NOW}`,
  30: `shop CVE-2020-28500 accepted unused ${NOW + 31000000} held\nwiki CVE-2023-44487 postponed planned ${NOW - 86400} ended`,
  29: `ActiveState=inactive\nResult=success\nExecMainExitTimestamp=@${NOW - 7200}`,
  28: 'shop feat-basket-3fa91c https://feat-basket-3fa91c--shop.example.org\nshop redesign https://redesign--shop.example.org',
  10: '22 one address\n80 all addresses\n443 all addresses\n5432 one address',
  11: `current=${'a'.repeat(40)} previous=${'b'.repeat(40)}`,
  12: 'ActiveState=active\nNRestarts=0\nMemoryCurrent=18874368',
  13: 'ActiveState=active\nNRestarts=1\nMemoryCurrent=134217728',
  27: `at=${NOW}\nwiki newer ${NOW - 86400}\nnight wiki ok ${NOW - 604800}`,
  26: `tool=fail2ban\nat=${NOW}\nnever=127.0.0.1,100.64.0.0/10\nstate=up\nwatch sshd\nwatch nidril-web\nblocked 203.0.113.9 nidril-web ${NOW + 1800}\nblocked 2001:db8::7 sshd ${NOW + 7200}`,
  22: 'key=demo\ngroup company\nset company MAIL_HOST\nset company STRIPE_KEY\napp shop\nfrom shop company\nset shop MAIL_PASSWORD\nset shop STRIPE_KEY\napp shop@previews\nset shop@previews STRIPE_KEY\napp wiki\napp shop@forge\nset shop@forge TOKEN\napp blog@forge',
  21: 'at=1767225600\nlast=1767225600\nfailed=-\nnext=1767312000\nstorage=ok\nplace=here\nsize=734003200\ncopies=11\ntrial=ok 1767225600 48\ndatabase notes\nfiles wiki\ncontroller nidril',
  20: 'enabled=yes\nopenable=80,443,8443\ntcp 22 host\ntcp 80 console\ntcp 443 console\nudp 51820 host\ntcp 9100 host wg0',
  19: 'at=1767225600\nshop.example.org valid 4102444800\nold.example.org untrusted 4102444800',
  25: '2026-12-02T08:14:03Z connection refused by 127.0.0.1:5432\n2026-12-19T21:40:55Z connection refused by 127.0.0.1:5432',
  24: 'tool=pocket-id\naddress=https://signin.example.org\ngatus signin\nprometheus signin\nshop none\nwiki signin',
  23: `tool=prometheus\nat=${NOW}\ncpu 12 9 71\nmemory 54 51 63\ndisk 37 36 37\nload shop 8.4 5.2 31.7 312 290 418\nload wiki 0.3 0.2 4.1 96 94 120\nload api - 1.1 6 - 140 155\nhours shop cpu 2.1,1.8,1.2,1,0.9,1.1,2.4,4.6,7.8,9.2,8.8,7.1,6.4,8.9,11.2,9.7,8.1,6.6,5.9,7.4,8.8,6.2,4.1,8.4\nhours shop memory 262,260,258,255,-,-,270,281,296,310,318,305,299,312,330,324,311,300,296,304,312,301,288,312`,
  18: `tool=gatus\nat=${NOW}\nshop up 42 100 60\nwiki down 0 35 60`,
  17: 'model=exemple\nat=1767225600\nplace=local\n>exposure=public\n>CVE-2021-44906 critical 9.8 - minimist 1.2.0 1.2.6\n<minimist 1.2.0 : une requête peut modifier des objets internes de Node. L’application étant publique, corriger d’abord cette faille.\n<Je ne sais pas si le code lit des arguments venant d’un visiteur.',
  15: 'scanned=1767225600\ndatabase=2026-01-01T06:00:00Z\nexposure=public\ntotal=3\nfixable=3\nCVE-2021-44906 critical 9.8 - minimist 1.2.0 1.2.6\nCVE-2020-8203 high 7.4 - lodash 4.17.15 4.17.19\nCVE-2020-28500 medium 5.3 - lodash 4.17.15 4.17.21',
  16: 'scanned=1767225600\ndatabase=2026-01-01T06:00:00Z\nexposure=private\ntotal=2\nfixable=1\nCVE-2023-44487 high 7.5 exploited nghttp2 1.52.0 1.57.0\nCVE-2021-44906 critical 9.8 - minimist 1.2.0 -',
  14: '2026-01-01T10:00:00 web-1 shop[812]: listening on 8602\n2026-01-01T10:00:04 web-1 shop[812]: GET / 200\n2026-01-01T10:01:12 web-1 shop[812]: token [hidden]',
}

export async function demo(name, body) {
  if (name === 'job' && OUTPUTS[body?.id]) return { ...DATA.jobs.find((job) => job.id === body.id), output: OUTPUTS[body.id] }
  if (name in DATA) return structuredClone(DATA[name])
  throw Object.assign(new Error('403'), { status: 403 })
}
