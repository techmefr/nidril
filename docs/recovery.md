# Sauvegardes et reprise

Une redondance ne remplace jamais une sauvegarde : elle recopie aussi les erreurs.

## Activer

    services.nidril.backup = {
      enable = true;
      paths = [ "/var/lib/mon-application" ];
      objectives.blog = { rpoHours = 24; rtoHours = 4; };
    };

Sont gardés sans rien déclarer : les données du contrôleur et les bases PostgreSQL de
Nidril, par une copie cohérente ; les dossiers de données des applications
(Dockerfile, Compose, images), copiés pendant leur utilisation
(`applications = false;` pour ne pas les garder). Ne le sont pas : les variables et
secrets de `/var/lib/nidril-secrets`, et les caches Redis. Ajoutez-les à `paths` si
le dépôt et son mot de passe vous conviennent pour cela. Un
dossier contenant une base en cours d'écriture doit passer par `dumps`.

Un dépôt sur le même disque protège des erreurs, pas de la perte du serveur.
Visez un autre lieu : un serveur à vous, ci-dessous, ou un stockage S3
(`repository = "s3:..."`, identifiants dans `environmentFile`).

## Copier un service extérieur, arrêté

Un service que Nidril ne gère pas peut avoir des fichiers qui ne sont entiers qu'une
fois le service arrêté :

    services.nidril.backup.cold.jellyfin = {
      unit = "jellyfin.service";
      paths = [ "/var/lib/jellyfin" ];
    };

À chaque sauvegarde, le service s'arrête, ses dossiers sont copiés sur place, puis il
repart aussitôt, avant l'envoi. Il repart aussi quand la copie échoue, et reste arrêté
s'il l'était déjà. Sans la place pour cette copie, il n'est pas arrêté et la sauvegarde
échoue en le disant. `nidril-restore-drill /nouveau-dossier` rend ses fichiers sous
`var/lib/nidril-backup/staging/cold/jellyfin`.

## Garder les sauvegardes sur un autre serveur

Tout serveur qui accepte le SFTP convient, sans rien de Nidril :

    services.nidril.backup.sftp = {
      host = "store.example.org";
      user = "nidril";
      directory = "/backups/web-1";
      hostKey = "ssh-ed25519 AAAA...";
    };

`hostKey` est la clé publique de ce serveur, lue sur place dans
`/etc/ssh/ssh_host_ed25519_key.pub` ; un serveur qui en présente une autre ne reçoit rien.
Cette machine crée sa propre clé. Donnez sa partie publique au compte du serveur de
sauvegarde (`authorized_keys`), puis lancez une première sauvegarde :

    nidril-backup-key access
    systemctl start restic-backups-nidril

Les fichiers y arrivent chiffrés. Mais ce compte peut aussi les effacer : si la machine est
compromise, ses sauvegardes le sont. Gardez des instantanés du côté de ce serveur, et un
compte par machine, limité au SFTP.

## Garder la clé ailleurs

**Sans la clé, rien n'est récupérable.** Elle est dans `/var/lib/nidril-backup/password`.
En root :

    nidril-backup-key show     l'adresse du dépôt et la clé, à ranger hors de la machine
    nidril-backup-key check    demande la clé rangée, et vérifie qu'elle ouvre les sauvegardes

L'écran Sauvegardes et `nidril-backup-status` disent quand cette vérification a réussi pour
la dernière fois, jamais la clé. Une mauvaise clé arrête toute restauration avant la
première écriture.

## Suivre

    nidril-backup-status

Code de sortie 1 si une sauvegarde manque à un objectif. Le contrôle
d'intégrité de restic tourne à chaque sauvegarde.

L'écran Sauvegardes montre la même chose, et l'action `backups` la lit avec le droit
de lire `host`. L'adresse du dépôt n'y figure pas.

## Tester la restauration

« Tester la restauration », ou `start nidril-backup-trial`, relit toute la dernière
sauvegarde dans un dossier à part, vérifie chaque fichier, recharge les bases dans un
serveur PostgreSQL fait pour cela, sans réseau, puis efface tout. Rien n'est remplacé.
Il faut deux fois la taille des données en espace libre. L'essai n'est jamais lancé
tout seul.

## Restaurer une seule application

Depuis l'écran Sauvegardes, « Restaurer » demande quelle copie reprendre. L'action est
`restore boutique 1a2b3c4d`, puis `restore boutique undo` ou `restore boutique keep` ;
elle prend le droit de déployer l'application, et une seule tourne à la fois. La copie
est toujours nommée. L'issue se lit dans l'écran, et le détail dans le journal
`nidril-restoring`.

Ou sur la machine, en root :

    nidril-restore copies
    nidril-restore app boutique 1a2b3c4d

Les données et la base de l'application reviennent comme dans cette sauvegarde
(`latest`, la dernière, si rien n'est précisé). Les autres applications ne bougent
pas. Tout est préparé et vérifié à côté avant que l'application soit arrêtée ; si elle
ne tient pas cinq secondes avec ces données, ce qui était là est remis.

Ce qui était là est gardé jusqu'à votre choix :

    nidril-restore undo boutique    revenir à l'état d'avant
    nidril-restore keep boutique    l'effacer et garder ce qui a été restauré

Il faut la place des deux. Ne sont pas repris : le code et la version de
l'application, ses variables, son cache Redis. Un fichier de base copié pendant une
écriture (SQLite, ou la base d'une pile Compose) peut être incomplet.

Une base créée à part revient seule, par son nom : `nidril-restore app ledger`. Pendant
l'échange, quelques secondes, ceux à qui elle est donnée n'y entrent pas. Pour MariaDB, la
copie est d'abord chargée par un serveur fait pour cela, puis par un compte qui n'a accès
qu'à cette base ; ce qui était là est gardé écrit dans
`/var/lib/nidril-backup/aside-mariadb`. Une copie qui contient une vue ou un déclencheur au
nom d'un administrateur de MariaDB est refusée.

## Reprendre un fichier

    nidril-restore look 1a2b3c4d /var/lib/nidril-containers/wiki
    nidril-restore take 1a2b3c4d /var/lib/nidril-containers/wiki/page /tmp/repris

Toujours dans un dossier neuf : ce qui est utilisé n'est pas touché.

## Tout restaurer

    nidril-restore-drill /tmp/essai

Toujours dans un dossier neuf. Vérifiez le contenu, arrêtez le service, puis
remplacez à la main. Notez la date : `nidril-backup-status` la montre.

## Restaurer sans Nidril

Les sauvegardes sont au format de [restic](https://restic.net). Sur n'importe quelle
machine, avec l'adresse et la clé données par `nidril-backup-key show`, et un accès SSH à
vous au serveur de sauvegarde :

    restic -r sftp:nidril@store.example.org:/backups/web-1 restore latest --target /root/repris

Les dossiers reviennent sous leur chemin d'origine. Les bases sont dans
`var/lib/nidril-backup/staging/dumps` : `postgres` se recharge avec `psql -f`, chaque
`mariadb-<base>` avec `mariadb <base> <`. Si le serveur de sauvegarde n'écoute pas sur le
port 22, écrivez ce port dans `~/.ssh/config`.

## Ce qui se reprend séparément

- **Contrôleur** : `nidril-fleet restore <copie> <dossier-vide>` ; les tâches en
  cours reviennent `unknown` ou annulées.
- **Agents** : réinstaller puis réémettre leur certificat (`nidril-fleet issue`).
- **Autorité et certificats** : `ca.key` est dans la copie du contrôleur. Si elle
  a fuité, ne restaurez pas : créez une nouvelle autorité et réenrôlez tout.
- **Droits et révocations** modifiés après la sauvegarde : à réappliquer.

## Être prévenu

    services.nidril.backup.notify.url = "https://ntfy.example.org/sauvegardes";

Un échec est signalé tout de suite ; chaque matin, un état en erreur est envoyé.
Abonnez l'application ntfy du téléphone au même sujet. `tokenFile` porte le
jeton si le serveur en demande un.
