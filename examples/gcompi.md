# Gcompi — premier pilote

Gcompi est un site Astro statique dont le contenu éditorial est géré par
Strapi et PostgreSQL. Le code source reste sur GitHub ; le CMS n'est pas
exposé publiquement. Nidril publiera seulement le résultat statique de la
construction, pas le checkout. Aucun nom de machine privée, IP, secret ou
configuration réelle de l'infrastructure n'est nécessaire dans ce dépôt public.

## Phase actuelle : essai local (pas de déploiement réel)

Après un build validé depuis un checkout isolé, avec les paramètres CMS
strictement nécessaires fournis uniquement à l'environnement de build :

```bash
# Dans le checkout Gcompi, configuration CMS déjà fournie par l'opérateur
rev="$(git rev-parse HEAD)"
npm ci
CMS_REQUIRED=true npm run build
nidril plan dist "$rev" --exclude preview
# Racine de test dédiée, existante et contrôlée par le publisher
nidril deploy /var/lib/nidril dist "$rev" --apply --exclude preview
nidril status /var/lib/nidril
```

Les commandes ci-dessus ne sont pas à lancer sur le serveur avant validation
NixOS et accord de l'opérateur. Les tests de développement peuvent utiliser
une racine temporaire locale. La recette de build actuelle de Gcompi demande
une version compatible de Node, les valeurs CMS_URL, CMS_READ_TOKEN et SITE_URL
et doit échouer en cas d'indisponibilité du CMS. Nidril ne gère pas encore ces
étapes ni la provenance. Les secrets ne doivent jamais être transmis à un build
issu d'une révision non approuvée.

Nginx servira uniquement le lien `current/` : aucun accès à la racine, au journal,
aux releases inactives ni à Strapi. La configuration du site et du CMS reste
dans le dépôt d'infrastructure privé. Ce dépôt n'altère ni DNS ni pare-feu.

## Phase suivante : automatisation

Une seule chaîne de publication Nidril :
- événement GitHub vérifié ou demande CMS authentifiée ;
- dépôt et commit autorisés, puis job durable et sérialisé ;
- build isolé du frontend et filtrage du contenu synthétique ;
- vérification des artefacts, publication atomique ;
- vérification HTTP (dont identification de la bonne release) ;
- rollback de la version statique précédente si nécessaire ;
- résultat observable et historisé.

Les bases et les médias du CMS nécessitent leur propre sauvegarde et restauration ;
ne jamais lancer de migration automatique non testée ni restaurer une base via
le rollback d'un artefact.
