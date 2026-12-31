# Sauvegardes et reprise

Une redondance ne remplace jamais une sauvegarde : elle recopie aussi les erreurs.

## Activer

    services.nidril.backup = {
      enable = true;
      paths = [ "/var/lib/mon-application" ];
      dumps.postgres = "runuser -u postgres -- pg_dumpall";
      objectives.blog = { rpoHours = 24; rtoHours = 4; };
    };

Les données du contrôleur sont copiées de façon cohérente sans rien déclarer. Un
dossier contenant une base en cours d'écriture doit passer par `dumps`.

**Le mot de passe** est dans `/var/lib/nidril-backup/password`. Copiez-le hors de
la machine : sans lui, rien n'est récupérable.

Un dépôt sur le même disque protège des erreurs, pas de la perte du serveur.
Visez un autre lieu (`repository = "s3:..."`, identifiants dans `environmentFile`).

## Suivre

    nidril-backup-status

Code de sortie 1 si une sauvegarde manque à un objectif. Le contrôle
d'intégrité de restic tourne à chaque sauvegarde.

## Restaurer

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
