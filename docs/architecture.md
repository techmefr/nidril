# Architecture — décisions et limites

## Premier incrément (implémenté dans les sources, à valider par CI)

Le workspace Cargo découple le domaine, l'adaptateur de publication statique et
la CLI. Pas de dépendance externe Rust dans ce premier incrément.

```text
build isolé (futur connecteur Git/CI)
    |
    v
artifact statique + révision immuable
    |
    v
plan en lecture seule -> publication explicitement confirmée
                         |
                         v
                verrou exclusif de la racine
                         |
                  staging + validation
                         |
                 releases/<revision> (une fois)
                         |
               lien current (rename atomique)
                         |
               vérification locale du pointeur
                         |
              nginx sert uniquement current/
```

- Aucune opération NixOS privilégiée, aucun serveur réseau.
- Les chaînes de révision sont limitées aux identifiants Git complets en hexadécimal.
- Une release n'est jamais écrasée ; les symlinks, fichiers spéciaux et fichiers
  cachés dans les artefacts sont refusés. Le répertoire synthétique `preview/`
  à la racine est exclu. C'est pour le pilote Gcompi ; à terme, la politique
  d'inclusion/exclusion sera configurable via l'adaptateur.
- Le plan est informatif (nombre de fichiers et octets), sans preuve
  cryptographique ni attestation d'un build. Il est recalculé au déploiement.
- L'artefact doit provenir d'un producteur de confiance, être isolé et ne pas
  être modifié pendant le déploiement ; ce n'est pas un extracteur d'archives
  non fiables, ni une protection contre un écrivain local concurrent hostile.
- La racine de déploiement est créée par l'opérateur et contrôlée exclusivement
  par le compte Unix du publisher. Les chemins et le journal sont de confiance.
  Aucun accès réseau, root, sudo ou démon Nix nécessaire au CLI.
- Le verrou empêche deux mutations Nidril simultanées d'une même racine.
  Un verrou laissé après arrêt brutal exige une réconciliation humaine.
- Le fichier audit.log contient les intentions et activations avec révision et
  horodatage. L'OS fournit l'identité, pas un principal authentifié par Nidril.
  Ce journal n'est pas encore résistant à l'altération ou un service d'audit.
- L'activation atomique concerne le **lien current**, pas l'ensemble des journaux
  et pointeurs. Une erreur de fsync ou un crash après renommage peut laisser
  la nouvelle release active. Vérifier `status`, le journal et les liens avant
  de relancer. Ne jamais supposer que le déploiement a échoué sans effet.
- Le rollback inverse current/previous en conservant les deux artefacts. Pas de
  transaction multi-pointeurs, pas de rollback automatique HTTP dans cet incrément.
- Les versions antérieures sont conservées sans expiration automatique.
  L'opérateur doit surveiller l'espace ; limites par artefact : 100 000 fichiers,
  2 Gio, profondeur de répertoires 64.
- Les secrets ne font jamais partie d'un artefact de publication.

## Cible (non implémentée)

```text
CLI / UI / MCP
    |
  API + IAM/politique
    |
  jobs durables + audit + orchestration
    |
  HTTPS mTLS sortant de l'agent
    |
  agent non-root
    |
  exécuteurs typés (statique, NixOS, OCI, scripts)
```

Les agents ne sont pas authentifiés par des paramètres d'une requête.
Les identités, certificats, révocations et délégations sont séparés.
Autorisation refus par défaut, par projet, machine, action, environnement ;
nouvelle décision à l'exécution. Les jobs ciblent une révision verrouillée,
sont audités et ont un état durable, idempotent autant que possible.

Le futur exécuteur système très restreint sera séparé de l'agent réseau.
La publication statique reste non privilégiée. Les applications n'ont pas
accès au daemon Nix en tant qu'administrateur.

ADR restant à prendre : transport et CA, SQLite ou PostgreSQL, crates
asynchrones/HTTP/TLS, signature et provenance, isolation des builds, format de
manifeste et interface web. Intégrer OpenTelemetry lors de l'introduction de
l'orchestrateur asynchrone, avec secrets filtrés et audit durable indépendant.

## Portes de validation avant production

1. Compilation + tests + CI verte.
2. Package et module NixOS évalués, tests en VM.
3. Déclencheur Git authentifié et allowlist de dépôts/révisions, isolation du
   build et secrets de lecture à privilège minimal. Pas de hook arbitraire.
4. Attestation/digest du résultat et protection contre rejouements.
5. Contrôle HTTP de la release réellement servie, timeout et rollback automatique
   vérifié ; état inconnu en cas d'interruption, réconciliation.
6. Sécurité du contrôleur/agent : mTLS, rotation, révocation, permissions, audit,
   tests négatifs, limites et journalisation.
7. Sauvegarde et restauration testées des données ; le rollback du site
   statique ne restaure jamais une base ou les secrets.
8. Validation de l'opérateur avant activation du service, ouverture de ports,
   DNS ou changement de trafic.
