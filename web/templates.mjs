// Applications known to run from their public image with one port and one folder. Each
// version is one that was published: the console says later when a newer one exists.
// `access` tells who may get in once it runs, as the application itself decides it.
export const TEMPLATES = [
  { name: 'vaultwarden', title: 'Vaultwarden', use: 'usePasswords', access: 'accessSignup', image: 'docker.io/vaultwarden/server:1.38.0', port: '80', data: '/data' },
  { name: 'gitea', title: 'Gitea', use: 'useCode', access: 'accessFirst', image: 'docker.io/gitea/gitea:29.0.0', port: '3000', data: '/data' },
  { name: 'n8n', title: 'n8n', use: 'useAutomation', access: 'accessFirst', image: 'docker.io/n8nio/n8n:3.8.6', port: '5678', data: '/home/node/.n8n' },
  { name: 'node-red', title: 'Node-RED', use: 'useAutomation', access: 'accessOpen', image: 'docker.io/nodered/node-red:5.0.12', port: '1880', data: '/data' },
  { name: 'grafana', title: 'Grafana', use: 'useCharts', access: 'accessKnown', image: 'docker.io/grafana/grafana:13.4.1', port: '3000', data: '/var/lib/grafana' },
  { name: 'nocodb', title: 'NocoDB', use: 'useTables', access: 'accessFirst', image: 'docker.io/nocodb/nocodb:2026.12.2', port: '8080', data: '/usr/app/data', memory: '1024' },
  { name: 'kanboard', title: 'Kanboard', use: 'useBoards', access: 'accessKnown', image: 'docker.io/kanboard/kanboard:v1.2.60', port: '80', data: '/var/www/app/data' },
  { name: 'memos', title: 'Memos', use: 'useNotes', access: 'accessFirst', image: 'docker.io/neosmemo/memos:26.11.3', port: '5230', data: '/var/opt/memos' },
  { name: 'trilium', title: 'Trilium', use: 'useNotes', access: 'accessFirst', image: 'docker.io/triliumnext/trilium:v0.109.1', port: '8080', data: '/home/node/trilium-data' },
  { name: 'freshrss', title: 'FreshRSS', use: 'useFeeds', access: 'accessFirst', image: 'docker.io/freshrss/freshrss:1.31.1', port: '80', data: '/var/www/FreshRSS/data' },
  { name: 'changedetection', title: 'changedetection.io', use: 'usePages', access: 'accessOpen', image: 'docker.io/dgtlmoon/changedetection.io:0.71.5', port: '5000', data: '/datastore' },
  { name: 'actual', title: 'Actual Budget', use: 'useBudget', access: 'accessFirst', image: 'docker.io/actualbudget/actual-server:27.1.0', port: '5006', data: '/data' },
  { name: 'wallos', title: 'Wallos', use: 'useBudget', access: 'accessFirst', image: 'docker.io/bellamy/wallos:6.4.0', port: '80', data: '/var/www/html/db' },
  { name: 'mealie', title: 'Mealie', use: 'useRecipes', access: 'accessKnown', image: 'ghcr.io/mealie-recipes/mealie:v3.33.0', port: '9000', data: '/app/data' },
  { name: 'drawio', title: 'draw.io', use: 'useDrawings', access: 'accessOpen', image: 'docker.io/jgraph/drawio:33.0.9', port: '8080', data: '' },
  { name: 'cyberchef', title: 'CyberChef', use: 'useEncoding', access: 'accessOpen', image: 'ghcr.io/gchq/cyberchef:11.7.0', port: '8080', data: '' },
]
