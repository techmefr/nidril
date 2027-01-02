# Roadmap

Checked means present in `main` and covered by tests. Nothing is production-ready yet.

## Publishing

- [x] Atomic static releases, rollback, journal
- [x] Build from Git, HTTP check, automatic rollback, recovery after a crash
- [x] GitHub, Gitea, Forgejo and GitLab webhooks (simulated deliveries)
- [x] Bounded release history
- [x] NixOS module for the publisher
- [x] Private previews of the branches of a static site
- [x] Private previews of the branches of an application, without its secrets, database or network
- [x] Previews turned on and listed from the console
- [x] Scheduled tasks of a Node application from the console
- [x] State and address of each commit and preview shown by the forge
- [x] Variables shared by several applications, by groups given one by one
- [x] Speed seen by visitors, without their address or a cookie
- [x] Publications with their time and journal, a failed build included
- [x] A build stopped, or tried again, from the console
- [x] Alerts sent to Slack, Discord, ntfy, Telegram, Gotify, by mail or to a webhook chosen from the console
- [x] Paths of an application sent elsewhere, for good or for now
- [x] Pages that tell anyone whether chosen applications answer, with their last thirty days
- [x] Pages seen and sites visitors came from, without cookie nor address
- [x] Journals sent as they are written to a collector chosen from the console
- [x] Traces of the Node applications and load of the host sent to an OpenTelemetry collector
- [x] Scheduled tasks suspended and resumed, and tasks that only run on demand
- [x] A forge linked from the console, without reading a secret on the host
- [x] Folder, scripts, result and Node version of a build from the console, with npm, pnpm or yarn, in a repository of several packages
- [x] Secret addresses that publish an application, for a CMS or a script
- [x] A database created apart given to applications, and taken back
- [x] MariaDB beside PostgreSQL, for what needs MySQL
- [x] A database opened for a while through SSH, and filled from a dump, from the console
- [x] A Node application stopped without visitors, and started by the next one
- [x] Publish by `git push` to the host, or a folder as it is, without a forge
- [x] Publish the branch from the console, without a push
- [x] Size of the requests, delay of the answers and HTTP headers of each application
- [x] A task run before each release of a Node application, which a failure stops
- [x] Applications put under maintenance, with a page of a few words
- [x] Publications frozen for a while, with the reason told to whoever asks
- [x] A preview shown to someone by a link that expires, or to a machine by a token
- [x] A release shown to a growing share of the visitors, compared with the live one, given up at any time
- [x] Pages already open kept on their release, and no interruption between two releases of a Node application
- [x] Files of the release before still answered by a static site, to the pages already open
- [x] Requests, failures and duration of each application, its processor and its memory, over a day
- [x] Pages answered from a copy of their release, made again after a delay or a call
- [x] Images resized and converted on request, for declared widths, qualities and origins
- [x] Previews of an application built from a Dockerfile, in a container without network
- [x] Previews of a Compose file, with all its services and variables of their own
- [x] Builds without the files, the processes or the loopback of the host
- [x] Time and memory limits of a build, which gives way to what is served
- [x] A build stopped from the console, or asked again
- [x] Sites and Node applications built on another host

## Fleet and control

- [x] Controller and agents over mutual TLS, certificate renewal and revocation
- [x] Inventory, heartbeat, dated rights, durable jobs
- [x] Teams: rights given to several people at once, and lost on leaving
- [x] Operator API, command line, local web console
- [x] Backup, restore and NixOS virtual machine tests
- [x] Approval of a plan by someone else, in a protected environment
- [x] Pages and filters for the jobs and the audit in the API
- [ ] Several controllers

## Next

- [x] A place for the files of applications, reached as S3 is, by a tool that can be changed
- [x] Variables and secrets set from the console, sealed for their host
- [x] External secret stores
- [x] Container, Dockerfile and Compose workloads
- [x] Address of an application, private or public, from the console
- [x] Other addresses sent to it, each with its certificate
- [x] Certificates really served, and their end
- [x] Firewall ports, among those the host leaves to the console
- [x] Backups of application data, restore tried from the console
- [x] DNS records read, and changed one address at a time when asked (OVH, Cloudflare; simulated providers)
- [x] Known vulnerabilities of applications and images, ordered by exposure
- [x] Flaws explained by a local model or a provider
- [x] A flaw put off or accepted, and told again when what was known changes
- [x] Security settings of each host, read and scored
- [x] Health of the disks, arrays and volumes of each host, with an alert
- [x] What takes the disk of each host, and what each clean-up gives back
- [x] A second tool to look for vulnerabilities
- [x] What each application is made of, searched on every host (SBOM)
- [x] Images refused unless signed by who they should be
- [x] Newer packages for NixOS prepared, shown, applied and taken back from the console
- [x] Accounts and SSH keys that open a session on each host, and an alert on a new one
- [x] Vulnerabilities of the packages of the system
- [x] Availability of applications, by a tool that can be changed
- [x] A portal where each person finds the applications and links open to them
- [x] Addresses elsewhere watched from the console, with an alert when one stops answering
- [x] One sign-in with passkeys before the tools without accounts
- [x] The same before deployed applications
- [x] Another provider of sign-in
- [x] Addresses that insist are blocked, and let back from the console
- [x] A second tool for blocking
- [x] A registry for the images of one's own applications
- [x] Applications ready to install, with their image, port and data folder known
- [x] Rights by project in the registry
- [ ] A second tool for the registry
- [x] A vault for the secrets of applications, filled on the host
- [x] Variables sent from the console kept in the vault, where there is one
- [x] The vault for Compose files
- [ ] A second tool for the vault
- [x] One application restored alone from a backup, or one file of it
- [x] Backups on a server of one's own over SSH, readable without Nidril, their key checked from its copy
- [x] The same from the console, with a way back
- [x] Requests limited and addresses refused, application by application
- [x] Newer images told, and taken at night after a backup
- [x] A .env file imported whole, without showing a value
- [x] Applications opened to some groups of the sign-in only
- [x] Journals kept longer and searched, by a tool that can be changed
- [x] Load of the host over time, by a tool that can be changed
- [x] Requests, failures and duration of each application, with an alert
- [x] Load and memory of each application over time
- [x] MCP access, to read or to act as an operator
- [x] A mail relay given to the applications of your choice, and tried from the console
- [x] Signed events sent to other tools, tried again and sent again
- [x] Scripts of each host, started with their values, on a calendar or after another one
