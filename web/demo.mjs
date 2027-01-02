// Invented data for looking at the screens without a controller: nothing here
// reaches any machine, and every change is refused.
const place = { organisation: 'exemple', project: 'site', environment: 'production' }

const NOW = Math.floor(Date.now() / 1000)
const day = (from) => new Date((NOW + from * 86400) * 1000).toISOString().slice(0, 10)

const flaw = (application, id, state, words, more = {}) => {
  const [severity, score, name, version, fixed] = words.split(' ')
  return { agent: 'web-1', application, flaw: id, state, person: null, reason: null, until: null, severity, score, exploited: false, package: name, version, fixed_version: fixed, exposure: 'public', scanned_at: 1767225600, changed_at: 1767225600, changed_by: null, ...more }
}

const named = (kind, more) => ({ kind, organisation: 'exemple', project: 'site', environment: null, agent: null, service: null, name: null, tags: [], quota: null, used: null, ...more })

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
      inventory: { os: 'linux', arch: 'x86_64', load: '0.42', cpus: '4', kernel: '6.12.8', version: '0.1.0', memory_kb: '8000000', memory_free_kb: '5200000', disk_free_percent: '63', failed_units: 'postgresql+nidril-scan' },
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
    { id: 43, agent: 'web-1', action: 'disks', key: 'aq', state: 'succeeded' },
    { id: 57, agent: 'web-1', action: 'nas grenier', key: 'nas', state: 'succeeded' },
    { id: 44, agent: 'web-1', action: 'accounts', key: 'ar', state: 'succeeded' },
    { id: 70, agent: 'web-1', action: 'support', key: 'support', state: 'succeeded' },
    { id: 45, agent: 'web-1', action: 'system', key: 'as', state: 'succeeded' },
    { id: 91, agent: 'web-1', action: 'generations', key: 'generations', state: 'succeeded' },
    { id: 46, agent: 'web-1', action: 'uses openssl', key: 'at', state: 'succeeded' },
    { id: 47, agent: 'web-1', action: 'scripts', key: 'au', state: 'succeeded' },
    { id: 48, agent: 'web-1', action: 'events', key: 'av', state: 'succeeded' },
    { id: 49, agent: 'web-1', action: 'space', key: 'aw', state: 'succeeded' },
    { id: 52, agent: 'web-1', action: 'units', key: 'az', state: 'succeeded' },
    { id: 51, agent: 'web-1', action: 'signals', key: 'ay', state: 'succeeded' },
    { id: 50, agent: 'web-1', action: 'silences', key: 'ax', state: 'succeeded' },
    { id: 34, agent: 'web-1', action: 'requests', key: 'ah', state: 'succeeded' },
    { id: 39, agent: 'web-1', action: 'speed', key: 'am', state: 'succeeded' },
    { id: 40, agent: 'web-1', action: 'visits shop', key: 'visits', state: 'succeeded' },
    { id: 38, agent: 'web-1', action: 'build shop 41', key: 'al', state: 'succeeded' },
    { id: 37, agent: 'web-1', action: 'builds blog', key: 'ak', state: 'succeeded' },
    { id: 36, agent: 'web-1', action: 'builds shop', key: 'aj', state: 'succeeded' },
    { id: 33, agent: 'web-1', action: 'copies', key: 'ag', state: 'succeeded' },
    { id: 32, agent: 'web-1', action: 'pages', key: 'af', state: 'succeeded' },
    { id: 31, agent: 'web-1', action: 'stages', key: 'ae', state: 'succeeded' },
    { id: 30, agent: 'web-1', action: 'decisions', key: 'ad', state: 'succeeded' },
    { id: 29, agent: 'web-1', action: 'inspect nidril-job-shop-clean', key: 'ac', state: 'succeeded' },
    { id: 28, agent: 'web-1', action: 'previews', key: 'ab', state: 'succeeded' },
    { id: 27, agent: 'web-1', action: 'updates', key: 'aa', state: 'succeeded' },
    { id: 26, agent: 'web-1', action: 'blocked', key: 'z', state: 'succeeded' },
    { id: 22, agent: 'web-1', action: 'variables', key: 'v', state: 'succeeded' },
    { id: 41, agent: 'web-1', action: 'databases', key: 'ao', state: 'succeeded' },
    { id: 42, agent: 'web-1', action: 'dns', key: 'ap', state: 'succeeded' },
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
    { id: 56, agent: 'web-1', action: 'domains', key: 'dm', state: 'succeeded' },
    { id: 61, agent: 'web-1', action: 'mesh', key: 'ms', state: 'succeeded' },
    { id: 63, agent: 'web-2', action: 'declared', key: 'mu', state: 'succeeded' },
    { id: 62, agent: 'web-2', action: 'mesh', key: 'mt', state: 'succeeded' },
    { id: 60, agent: 'web-1', action: 'found', key: 'fd', state: 'succeeded' },
    { id: 55, agent: 'web-1', action: 'devices', key: 'dv', state: 'succeeded' },
    { id: 54, agent: 'web-1', action: 'draw shop rate orders_total 5m 24h', key: 'bd2', state: 'succeeded' },
    { id: 53, agent: 'web-1', action: 'draw host cpu 24h', key: 'bd1', state: 'succeeded' },
    { id: 8, agent: 'web-1', action: 'capabilities', key: 'h', state: 'succeeded' },
    { id: 7, agent: 'web-2', action: 'capabilities', key: 'g', state: 'succeeded' },
    { id: 6, agent: 'web-1', action: 'restart nidril-app-shop', key: 'f', state: 'succeeded' },
    { id: 5, agent: 'web-1', action: 'create node shop https://forge.example/demo/shop main cache', key: 'e', state: 'succeeded' },
    { id: 4, agent: 'web-2', action: 'status shop', key: 'd', state: 'running' },
    { id: 3, agent: 'web-1', action: 'status blog', key: 'c', state: 'queued' },
    { id: 2, agent: 'web-1', action: 'rollback blog ' + 'a'.repeat(40), key: 'b', state: 'unknown' },
    { id: 1, agent: 'web-1', action: 'diagnose', key: 'a', state: 'succeeded' },
  ],
  job: { id: 1, agent: 'web-1', action: 'diagnose', key: 'a', state: 'succeeded', output: 'os=linux arch=x86_64', cancel_requested: false },
  rules: [
    { principal: 'demo', effect: 'allow', verb: 'read', organisation: 'exemple' },
    { principal: '@web', effect: 'allow', verb: 'deploy', organisation: 'exemple', project: 'site' },
  ],
  boards: [
    {
      version: 1,
      name: 'boutique',
      panels: [
        { kind: 'measure', title: 'Commandes par minute', host: 'web-1', application: 'shop', measure: 'rate orders_total 5m', hours: 24 },
        { kind: 'host', title: 'Charge de la machine', host: 'web-1', measure: 'cpu', hours: 24 },
        { kind: 'journal', title: 'Journal de la boutique', host: 'web-1', application: 'shop', words: '' },
        { kind: 'host', title: 'Disque de la machine absente', host: 'web-9', measure: 'disk', hours: 168 },
      ],
    },
  ],
  flaws: [
    flaw('shop', 'CVE-2021-44906', 'todo', 'critical 9.8 minimist 1.2.0 1.2.6', { person: 'Ana', changed_by: 'demo', changed_at: NOW - 7200 }),
    flaw('shop', 'CVE-2020-8203', 'progress', 'high 7.4 lodash 4.17.15 4.17.19', { person: 'Karim', changed_by: 'demo', changed_at: NOW - 90000 }),
    flaw('shop', 'CVE-2020-28500', 'not_applicable', 'medium 5.3 lodash 4.17.15 4.17.21', { reason: 'unused', until: NOW + 31000000, changed_by: 'demo', changed_at: NOW - 400000 }),
    flaw('shop', 'CVE-2022-46175', 'fixed', 'high 8.8 json5 1.0.1 1.0.2', { person: 'Ana' }),
    flaw('wiki', 'CVE-2023-44487', 'partial', 'high 7.5 nghttp2 1.52.0 1.57.0', { exploited: true, exposure: 'private', person: 'Karim', changed_by: 'demo', changed_at: NOW - 200000 }),
    flaw('wiki', 'CVE-2021-44906', 'new', 'critical 9.8 minimist 1.2.0 -', { exposure: 'private', fixed_version: null }),
  ],
  projects: [
    named('project', { name: 'Boutique en ligne', tags: ['client'], quota: 8, used: 5 }),
    named('environment', { environment: 'preview', name: 'Essais', quota: 1, used: 1 }),
    named('environment', { environment: 'production', used: 4 }),
    ...['shop', 'wiki', 'blog'].map((service) => named('service', { environment: 'production', agent: 'web-1', service, ...(service === 'shop' ? { name: 'Vitrine', tags: ['public'] } : {}) })),
    named('service', { environment: 'preview', agent: 'web-2', service: 'stock' }),
  ],
  members: [
    { organisation: 'exemple', team: 'web', principal: 'ana' },
    { organisation: 'exemple', team: 'web', principal: 'demo' },
  ],
  audit: [
    { at: NOW, actor: 'demo', verb: 'read', target: 'web-1', resource: 'blog', reference: 'c', allowed: true },
    { at: NOW - 600, actor: 'demo', verb: 'deploy', target: 'web-1', resource: 'nidril-app-shop', reference: 'f', allowed: true },
    { at: NOW - 3600, actor: 'demo', verb: 'deploy', target: 'web-1', resource: 'shop', reference: 'e', allowed: true },
  ],
  health: { version: '0.1.0', api: 1, status: 'degraded', agents: { online: 2, offline: 1 } },
}

const OUTPUTS = {
  70: `at=${NOW - 900}\ntable=${NOW - 30 * 86400}\nold=no\ntotal=7\nunread=\nitem ended node 20.19.1 2026-04-30 shop\nitem ending nextjs 15.1.2 ${new Date((NOW + 40 * 86400) * 1000).toISOString().slice(0, 10)} shop\nitem unknown wolfi 20230201 - wiki\nitem supported nuxt 4.2.1 - blog\nitem supported nixos 26.11 2027-06-30 host\nitem supported debian 12 2028-06-30 wiki\nitem supported postgresql 17.7 2029-11-08 host`,
  63: 'stock node\nmesh mesh\nmeshed=10.91.0.2\npeer=web-1 10.91.0.1\nserved=stock 28600 web-1',
  61: `key=aGVsbG8gZnJvbSB0aGUgc2FtcGxlIGhvc3Qga2V5ISE=\nendpoint=example.org:51821\naddress=10.91.0.1\npeer web-2 10.91.0.2 ${NOW - 40}`,
  62: `key=aGVsbG8gZnJvbSB0aGUgb3RoZXIgaG9zdCBrZXkgISE=\nendpoint=two.example.org:51821\naddress=10.91.0.2\npeer web-1 10.91.0.1 ${NOW - 40}`,
  60: `at=${NOW - 300}\ncontainer Old_notes docker up - docker.io/me/notes:3 8080 /data ready\ncontainer media-db-1 docker up media docker.io/library/postgres:16 5432 /var/lib/postgresql/data stack\ncontainer media-web-1 docker up media docker.io/me/media:2 80 - stack\ncontainer agenda podman stopped - docker.io/me/agenda:1 80 - settings\nunit mosquitto 1883\nunit vsftpd 21,990\ntook wiki docker old-wiki ${NOW - 90000} ok -\ntook photos docker photos ${NOW - 9000} failed room`,
  56: `application=shop\nmost=50\nserved=2\ndomain boutique.example.com served ${NOW - 800000}\ndomain shop.example.net served ${NOW - 9000}\ndomain new.example.net preparing ${NOW - 4}\ndomain scan.example.org refused ${NOW - 500}`,
  55: `tool=wireguard\nat=${NOW}\nkey=aGVsbG8gZnJvbSB0aGUgc2FtcGxlIGhvc3Qga2V5ISE=\nendpoint=example.org:51820\nnetwork=10.90.7.0/24\ndevice telephone-ana 10.90.7.2 ${NOW - 95} 7340032 61865984\ndevice portable 10.90.7.3 - 0 0\ndevice maison 10.90.7.4 ${NOW - 40} 91000000 812000000`,
  53: `from=${NOW - 86400}\nstep=1440\nvalues=${[...Array(61).keys()].map((i) => (i > 20 && i < 25 ? '-' : (18 + 9 * Math.sin(i / 7) + (i % 5)).toFixed(1))).join(',')}`,
  54: `from=${NOW - 86400}\nstep=1440\nvalues=${[...Array(61).keys()].map((i) => (i > 20 && i < 25 ? '-' : (8 + 6 * Math.cos(i / 9) + (i % 3)).toFixed(1))).join(',')}`,
  42: `zone example.org ovh read ${NOW - 120}\nzone example.net cloudflare unset ${NOW - 120}\naddress shop.example.org right 0123456789abcdef example.org own A=192.0.2.10 A=192.0.2.10 back\naddress blog.example.org elsewhere 1123456789abcdef example.org own CNAME=pages.example.com A=192.0.2.10 -\naddress wiki.example.org missing 2123456789abcdef example.org none - A=192.0.2.10 -\naddress mail.example.org mail 3123456789abcdef example.org own A=198.51.100.5 A=192.0.2.10 -`,
  41: `database notes postgresql nidril-guest-notes notes\ndatabase blog mariadb nidril-guest-blog blog\nopen notes read ${NOW - 600} ${NOW + 3000}\nopened blog write ${NOW - 90000} ${NOW - 75600}\nclosed blog write ${NOW - 75600} expired\nloaded blog ${NOW - 172800} ancien-blog.sql.gz\nopened notes read ${NOW - 600} ${NOW + 3000}\ndump ancien-blog.sql.gz 7340032 ${NOW - 172900}\nload blog ancien-blog.sql.gz done ${NOW - 172800} blog holds what was in ancien-blog.sql.gz`,
  39: `at=${NOW}\nweek shop 1840 2780 130 42\ndays shop 3410,3120,-,2890,2640,2590,2510`,
  40: `at=${NOW}\nviews 5230 610,720,805,690,840,765,800\npage 1840 /\npage 1210 /produits\npage 640 /produits/*\npage 410 /blog/caf%C3%A9\nfrom 920 www.google.com\nfrom 310 news.example`,
  38: 'npm ci\nadded 214 packages in 9s\nnpm run build\nsrc/basket.ts(14,7): error TS2322: Type string is not assignable to type number.\n\nthe build failed',
  37: `12 succeeded live ${'a'.repeat(40)} ${NOW - 86400} ${NOW - 86399} ${NOW - 86371}\n11 skipped live ${'d'.repeat(40)} ${NOW - 90000} ${NOW - 89999} ${NOW - 89998}`,
  36: `frozen ${NOW + 172800} Semaine des soldes\n42 running live ${'c'.repeat(40)} ${NOW - 40} ${NOW - 38} -\n41 failed feat-basket-3fa91c ${'e'.repeat(40)} ${NOW - 900} ${NOW - 898} ${NOW - 861}\n40 succeeded redesign ${'f'.repeat(40)} ${NOW - 5400} ${NOW - 5398} ${NOW - 5307}\n39 succeeded live ${'b'.repeat(40)} ${NOW - 9000} ${NOW - 8998} ${NOW - 8924}`,
  7: 'applications=\nservices=nginx\nreads=status,logs,inspect,ports\nchanges=rollback,create,remove,peer,part,serve,unserve,reach,unreach\nmesh=on\nmanaged=',
  8: 'applications=blog\nservices=nginx,nidril-app-shop,podman-wiki,nidril-scan,restic-backups-nidril,nidril-backup-trial\nreads=status,logs,inspect,ports\nchanges=generation,after,unroute,clone,reader,reach,serve,peer,part,adopt,propose,label,welcome,files,warn,mount,rule,indicate,protect,borrow,scrape,connect,cache,path,vouch,silence,mail,resend,rollback,restore,lend,load,point,create,update,remove,route,limit,refuse,previews,schedule,stages,pages,images,copies,share,measure,redirect,maintain,before,proxy,sleep,attach,hook,recipe,suspend,audience,announce,forward,push,join,follow,public,open\nmanaged=nidril-app-shop,podman-wiki,nidril-scan,restic-backups-nidril,nidril-backup-trial\nscanned=shop,wiki\nexplained=shop\ndecisions=on\nprobes=on\nfind=on\nsignin=on\nguard=on\nupdates=on\npreviews=on\nstages=on\npages=on\ncopies=on\nbuilds=shop,blog\nmetrics=on\nrules=on\ndraws=on\ndevices=on\nuplink=on\nmesh=on\nnas=grenier\ndomains=on\nrequests=on\nspeed=on\ncertificates=on\naudit=on\nfirewall=on\nbackups=on\ndatabases=on\ndns=on\nvariables=on\ncomponents=on\nscripts=on\nevents=on\nshares=nas,films',
  9: 'shop node\nenvois node\nunrouted=envois\nreader=shop ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB\nforge=shop git.example.org seen ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAICCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC\nwiki image\nnotes database\nprobes brick gatus\nmetrics brick prometheus\nnetwork brick wireguard\ntelephone-ana device\nportable device\nadmitted=shop /domains/known\nmaison device\nmesh mesh\nmeshed=10.91.0.1\npeer=web-2 10.91.0.2\nreached=shop STOCK_URL stock web-2 28600\nnumbered=maison 4\nphotos relay\nrelayed=photos photos.example.org maison https\nnumbered=telephone-ana 2\nnumbered=portable 3\nlogs brick victorialogs\ncompany group\nopen status\npartenaire watch\ncourrier unit\nsauvegarde unit\ncopie-nas signal\nrapport signal\npurge signal\ngalerie image\nvouched=wiki\nindicator=wiki commandes /api/stats data.orders Authorization STATS_KEY\nscraped=shop /metrics\nrule=shop erreurs share requests_total{code=5*} of requests_total 5m above 2\nrule=shop commandes rate orders_total 60m below 1\nconnected=wiki nas /bibliotheque\ncached=wiki /assets/* 86400\npath=shop /photos galerie strip public\nmounted=galerie wiki /srv/wiki\nquiet=load\nprotected=notes\nlabels=shop vitrine\nwatch=partenaire https://partner.example.org/health\naccueil portal\nroute=accueil home.example.org private\ndocumentation link\nlink=documentation https://docs.example.org\namong=documentation editors,writers\nshown=open wiki\nmoved=shop /docs/* /guide/* permanent\nmoved=shop /soldes /collections/hiver temporary\nroute=open status.example.org public\nshare=shop company\nsignin brick pocket-id\nguard brick fail2ban\nroute=shop shop.example.org public\njoin=wiki\namong=wiki editors,writers\nfollow=wiki\npreviews=shop\nstages=shop 10,50,100 60\npages=shop 60\ncopies=shop 600 / /blog /docs\nimages=shop 640,1200,1920 75 images.example.com\nbefore=shop migrate\npush=shop main\nkey=shop ana ssh-ed25519\nattached=shop notes\nhook=shop cms\naudience=shop\nsuspended=shop clean\nrecipe=shop folder=apps/web script=build:web watch=apps/web,packages\nsleep=shop 15\nproxy=shop 50 30\nheader=shop X-Frame-Options DENY\nheader=shop Referrer-Policy no-referrer\nschedule=shop clean daily\nschedule=shop digest weekly\nmeasured=shop\nredirect=shop shop.example.com\nlimit=shop 120\nmaintenance=wiki De retour à 18 h\nrefused=shop 203.0.113.9\nstatus=applied\nborrowed=shop wiki address=NUXT_PUBLIC_API_URL,ANON_KEY=NUXT_PUBLIC_ANON_KEY',
  52: `courrier postfix active ${NOW - 900000}\nsauvegarde restic-nas failed ${NOW - 5400}`,
  51: `address=https://signals.example.org\nsignal copie-nas 86400 ${NOW - 30000} ok ${NOW + 65040}\nsignal rapport 604800 ${NOW - 700000} ok ${NOW - 34720}\nsignal purge 3600 - ok ${NOW + 3900}`,
  50: `until wiki ${NOW + 7200} changement de disque\neach shop mon,tue,wed,thu,fri 22:30-01:00 Europe/Paris import de nuit`,
  49: `at=${NOW - 4000}\noffered=clean-store,clean-images\ndisk / 214748364800 118111600640 96636764160\nfree clean-store 30 19327352832\nfree clean-images 7 6442450944\nfree clean-journals 30 1073741824\npart store nix 47244640256\npart images podman 17179869184\npart databases postgresql 9663676416\npart releases shop 3221225472\npart journals systemd 2147483648\npart data wiki 1610612736`,
  48: `at=${NOW}\nreceiver chat good 0 ${NOW - 7180} signed publication.failed,alert.opened\nreceiver console silent 1 ${NOW - 90000} signed -\nsent 0123456789ab console publication.succeeded shop waiting 2 ${NOW - 240} 502\nsent 1123456789ab chat publication.failed wiki sent 1 ${NOW - 7180} 200\nsent 2123456789ab console alert.opened web-1 failed 6 ${NOW - 90400} -`,
  47: `at=${NOW}\ncount=3\nrun clean-store ${NOW - 500000} 74 ok schedule days=30\nrun export-orders ${NOW - 7200} 12 failed asked month=2026-12;format=csv\nscript clean-images - - - - 30 clean-store\ntext clean-images Free the disk of the container images nothing uses\nparam clean-images days number 7 1..365\nscript clean-store Sun_04:00 - - ${NOW + 90000} 60 -\ntext clean-store Free the disk of the former systems\nparam clean-store days number 30 1..365\nscript export-orders - - - - 15 -\ntext export-orders Write the orders of a month to a file\nparam export-orders month text - -\nparam export-orders format choice csv csv,json`,
  46: 'total=3\nhost openssl 3.6.0 -\nwiki openssl 3.0.17 deb\nnotes libopenssl3 3.1.4 rpm',
  91: `at=${NOW - 300}\ndrift declared ${NOW - 7200}\ngeneration 42 ${NOW - 2700000} 26.11.20261201.a1b2c3d runs,boots,started -\ngeneration 41 ${NOW - 5500000} 26.11.20261030.d4c3b2a - -\ngeneration 37 ${NOW - 12000000} 26.05.20260810.b7e6d5c apart before-move`,
  45: `at=${NOW - 300}\nversion=26.11.20261201.a1b2c3d\ndated=${NOW - 2800000}\nnewer=${NOW - 90000}\ndoing=-\nended=ready ${NOW - 600}\nrestarts=on\nrestart=no\nback=${NOW - 5600000}\nready=0123456789abcdfghijklmnpqrsvwxyz restart ${NOW - 90000}\ncount=4\nchange curl 8.17.0 8.18.0\nchange linux 6.18.3 6.18.7\nchange openssl 3.6.0 3.6.1\nchange nghttp3 - 1.13.1\ngeneration 42 ${NOW - 2700000} 26.11.20261201.a1b2c3d current\ngeneration 41 ${NOW - 5500000} 26.11.20261030.d4c3b2a -`,
  44: `at=${NOW - 500}\naccount root 0 locked root yes\nkey root ED25519 256 SHA256:demo1 full configuration ${NOW - 7200} portable\nkey root RSA 2048 SHA256:demo2 full hand - ancien-poste\naccount deploy 1000 set wheel yes\nkey deploy ED25519 256 SHA256:demo3 limited configuration ${NOW - 400000} forge`,
  57: `nas truenas here ${NOW - 200}\nkey reads\npools 2\npool data bad degraded:61%\npool boot good online:12%\ndisks 6\ndisk sdc bad faulted\nalerts 1\nalert bad Pool data state is DEGRADED\napps 9\napp photos worn stopped`,
  43: `at=${NOW - 600}\ndisk sda good - 34 18250 - Disque_A\ndisk sdb worn pending:8,replaced:3 41 41200 - Disque_B\ndisk nvme0n1 good - 38 9100 12 Disque_C\narray md0 good -`,
  35: `at=${NOW - 300}\npasswords bad sshd\nfirewall good -\nkeys bad 1:/var/lib/shop/secret\nclear good -\nage good 6\nrestart unknown -`,
  34: `at=${NOW}\nsince=${NOW - 86400}\nrecent shop 61 4\nday shop 11042 10105 612 242 83 734003200 180\nhours shop 210,160,90,60,40,35,70,180,420,610,700,742,690,655,702,731,760,810,842,901,870,640,520,604\nerrors shop 0,0,0,0,0,0,0,0,0,2,0,1,0,0,0,0,0,0,3,0,0,12,48,17\nrecent wiki 2 0\nday wiki 312 290 10 12 0 9437184 45\nhours wiki 0,0,0,0,0,0,0,4,21,30,28,19,25,31,22,18,20,24,19,17,14,10,8,2\nerrors wiki ${Array(24).fill(0)}`,
  33: `shop state=failing seconds=600 made=84 failing=1 at=${NOW} page=/blog/news status=502 since=${NOW - 240}`,
  32: `shop state=kept release=${'a'.repeat(40)} until=${NOW + 2400} health=good minutes=60 at=${NOW}`,
  31: `shop state=open release=${'c'.repeat(40)} previous=${'b'.repeat(40)} share=10 then=50 since=${NOW - 1200} held=none live=1840,3,42,180 next=207,0,38,165 steps=10,50,100 minutes=60 at=${NOW}`,
  30: `shop CVE-2020-28500 accepted unused ${NOW + 31000000} held\nwiki CVE-2023-44487 postponed planned ${NOW - 86400} ended`,
  29: `ActiveState=inactive\nResult=success\nExecMainExitTimestamp=@${NOW - 7200}`,
  28: `shop feat-basket-3fa91c https://feat-basket-3fa91c--shop.example.org\nshop redesign https://redesign--shop.example.org\nversion shop feat-basket-3fa91c ${'d'.repeat(40)} ${'1c'.repeat(32)} moved\nversion shop redesign ${'f'.repeat(40)} ${'7e'.repeat(32)} ready`,
  10: '22 one address\n80 all addresses\n443 all addresses\n5432 one address\nheld 443 nginx\nformer 127.0.0.1:8443',
  11: `current=${'a'.repeat(40)} previous=${'b'.repeat(40)}`,
  12: 'ActiveState=active\nNRestarts=0\nMemoryCurrent=18874368',
  13: 'ActiveState=active\nNRestarts=1\nMemoryCurrent=134217728',
  27: `at=${NOW}\nwiki newer ${NOW - 86400}\nnight wiki ok ${NOW - 604800}`,
  26: `tool=fail2ban\nat=${NOW}\nnever=127.0.0.1,100.64.0.0/10\nstate=up\nwatch sshd\nwatch nidril-web\nblocked 203.0.113.9 nidril-web ${NOW + 1800}\nblocked 2001:db8::7 sshd ${NOW + 7200}`,
  22: `key=demo\ndates=on\nends shop MAIL_PASSWORD ${day(-3)} 90 ${day(-93)} ended\nends shop STRIPE_KEY ${day(5)} never ${day(-200)} ending\nends courriel SMTP_PASSWORD never 180 ${day(-185)} due\nends company STRIPE_KEY ${day(200)} never ${day(-10)} good\ngroup host@assistant\ngroup company\nset company MAIL_HOST\nset company STRIPE_KEY\ngroup courriel\nset courriel SMTP_FROM\nset courriel SMTP_HOST\nset courriel SMTP_PASSWORD\nset courriel SMTP_PORT\nset courriel SMTP_SECURE\nset courriel SMTP_USER\napp shop\nlent shop NUXT_PUBLIC_API_URL\nlent shop NUXT_PUBLIC_ANON_KEY\nbuild shop public\nfrom shop company\nset shop MAIL_PASSWORD\nset shop STRIPE_KEY\nvault shop\noutside shop equipe vault read\ngiven shop SEARCH_KEY\napp shop@previews\nset shop@previews STRIPE_KEY\napp wiki\napp shop@forge\nset shop@forge TOKEN\napp blog@forge\napp shop@webhook\ngroup host@journals\ngroup host@traces\ngroup host@events\nset host@events URL\nset host@events SECRET\ngroup host@alerts\nset host@alerts URL`,
  21: 'at=1767225600\nlast=1767225600\nfailed=-\nnext=1767312000\nstorage=ok\nplace=here\nkey=-\nsize=734003200\ncopies=11\ntrial=ok 1767225600 48\ndatabase notes\nfiles wiki\ncold mediatheque\ncontroller nidril\nrestorable notes\nrestorable wiki\ncopy 1a2b3c4d 1767139200\ncopy 5e6f7a8b 1767225600\naside wiki 1767229200\nrestore wiki 5e6f7a8b done 1767229200',
  20: 'enabled=yes\nopenable=80,443,8443\ntcp 22 host\ntcp 80 console\ntcp 443 console\nudp 51820 host\ntcp 9100 host wg0',
  19: 'at=1767225600\nauthority TUlJQg==\nshop.example.org valid 4102444800\nold.example.org untrusted 4102444800',
  25: '2026-12-02T08:14:03Z connection refused by 127.0.0.1:5432\n2026-12-19T21:40:55Z connection refused by 127.0.0.1:5432',
  24: 'tool=pocket-id\naddress=https://signin.example.org\ngatus signin\nprometheus signin\nshop none\nwiki signin',
  23: `tool=prometheus\nat=${NOW}\nrule shop erreurs firing 3.412\nrule shop commandes ok 12.500\npublished shop ok 184 2000\ncpu 12 9 71\nmemory 54 51 63\ndisk 37 36 37\nload shop 8.4 5.2 31.7 312 290 418\nload wiki 0.3 0.2 4.1 96 94 120\nload api - 1.1 6 - 140 155\nhours shop cpu 2.1,1.8,1.2,1,0.9,1.1,2.4,4.6,7.8,9.2,8.8,7.1,6.4,8.9,11.2,9.7,8.1,6.6,5.9,7.4,8.8,6.2,4.1,8.4\nhours shop memory 262,260,258,255,-,-,270,281,296,310,318,305,299,312,330,324,311,300,296,304,312,301,288,312`,
  18: `tool=gatus\nat=${NOW}\nshop up 42 100 60\nwiki down 0 35 60\nfailing=wiki 9\npartenaire up 88 99 60\nexpiring=partenaire`,
  17: 'model=exemple\nat=1767225600\nplace=local\n>exposure=public\n>CVE-2021-44906 critical 9.8 - minimist 1.2.0 1.2.6\n<minimist 1.2.0 : une requête peut modifier des objets internes de Node. L’application étant publique, corriger d’abord cette faille.\n<Je ne sais pas si le code lit des arguments venant d’un visiteur.',
  15: 'scanned=1767225600\ndatabase=2026-01-01T06:00:00Z\nexposure=public\ntotal=3\nfixable=3\nCVE-2021-44906 critical 9.8 - minimist 1.2.0 1.2.6\nCVE-2020-8203 high 7.4 - lodash 4.17.15 4.17.19\nCVE-2020-28500 medium 5.3 - lodash 4.17.15 4.17.21',
  16: 'scanned=1767225600\ndatabase=2026-01-01T06:00:00Z\nexposure=private\ntotal=2\nfixable=1\nCVE-2023-44487 high 7.5 exploited nghttp2 1.52.0 1.57.0\nCVE-2021-44906 critical 9.8 - minimist 1.2.0 -',
  14: '2026-01-01T10:00:00 web-1 shop[812]: listening on 8602\n2026-01-01T10:00:04 web-1 shop[812]: GET / 200\n2026-01-01T10:01:12 web-1 shop[812]: token [hidden]',
}

// A build under way, whose lines come as time passes.
const WRITTEN = ['-- install --', 'added 412 packages in 9s', '-- build --', 'vite v7 building for production...', 'FEED_TOKEN [hidden]', 'transforming...', '✓ 318 modules transformed.', 'rendering chunks...', 'dist/assets/index.js 184.20 kB', '✓ built in 6.12s']
const FAILED = ['-- install --', 'added 412 packages in 9s', '-- build --', 'src/basket.ts(14,7): error TS2322: Type string is not assignable to type number.', '', 'preview=feat-basket-3fa91c', 'the build failed']
const SECONDS_A_LINE = 3
const WATCHED = /^build shop (\d+) (\d+)$/
const slices = new Map()

function slice(action) {
  const [, id, from] = WATCHED.exec(action).map(Number)
  const isLive = id === 42
  const begun = isLive ? NOW - 38 : NOW - 898
  const lines = isLive ? WRITTEN.slice(0, 1 + Math.floor((Date.now() / 1000 - NOW) / SECONDS_A_LINE)) : FAILED
  const end = isLive ? '- running' : `${begun + 37} failed`
  return `state=${isLive ? 'running' : 'failed'}\nfrom=${from}\nnext=${lines.length}\nlast=${lines.length}\nstep=fetch ${begun} ${begun + 2} succeeded\nstep=install ${begun + 2} ${begun + 13} succeeded\nstep=build ${begun + 13} ${end}\n\n${lines.slice(from).join('\n')}\n`
}

// A repository that can be run in two ways.
const PROPOSED = /^propose (\S+) (\S+) (\S+)$/
const proposed = (action) => {
  const [, app, source, branch] = PROPOSED.exec(action)
  return `unhandled=flake.nix\nchoice=node Next.js\nplan=together ${app} + create node ${app} ${source} ${branch}\nchoice=dockerfile 3000\nplan=together ${app} + create dockerfile ${app} ${source} ${branch} 3000`
}

export async function demo(name, body) {
  if (name === 'submit' && PROPOSED.test(body?.action)) {
    const id = 1000 + slices.size
    slices.set(id, proposed(body.action))
    return { id }
  }
  if (name === 'submit' && WATCHED.test(body?.action)) {
    const id = 1000 + slices.size
    slices.set(id, slice(body.action))
    return { id }
  }
  if (name === 'job' && slices.has(body?.id)) return { id: body.id, state: 'succeeded', output: slices.get(body.id) }
  if (name === 'job' && OUTPUTS[body?.id]) return { ...DATA.jobs.find((job) => job.id === body.id), output: OUTPUTS[body.id] }
  if (name in DATA) return structuredClone(DATA[name])
  throw Object.assign(new Error('403'), { status: 403 })
}
