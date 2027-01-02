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

**Le mot de passe** est dans `/var/lib/nidril-backup/password`. Copiez-le hors de
la machine : sans lui, rien n'est récupérable.

Un dépôt sur le même disque protège des erreurs, pas de la perte du serveur.
Visez un autre lieu (`repository = "s3:..."`, identifiants dans `environmentFile`).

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
