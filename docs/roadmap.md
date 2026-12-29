# Roadmap

## 0.1 — fondation locale

- [x] Sources Cargo modulaires, CLI, modèle de révision, politique exacte
- [x] Publication locale, pointeur atomique, rollback explicite, journal
- [x] Sources des tests unitaires et d'intégration, CI et recette Nix
- [ ] Compilation, tests Rust, validation NixOS en VM
- [ ] Digest du build, contrôle HTTP, crash recovery et politique de rétention
- [ ] Licence validée

## 0.2 — premier déploiement automatique de Gcompi

- [ ] Connecteur GitHub : révision fixe, déclenchement authentifié, refus défaut
- [ ] Runner Astro local séparé et non-root ; jeton CMS lecture seule hors Git
- [ ] File persistante, déduplication et un seul déploiement à la fois
- [ ] Vérification d'artefact, HTTP et rollback automatique testé
- [ ] Intégration nginx privée de validation, puis publication approuvée
- [ ] Métriques, logs et traces

## 0.3 — agents et contrôle

- [ ] Contrôleur Rust et agent séparé : enrôlement, mTLS, rotation/révocation
- [ ] Inventaire, heartbeat, permissions, plans approuvés et jobs durables
- [ ] Audit durable et export OTLP, tests d'intégration et de panne
- [ ] Adaptateur NixOS pour une VM ; exécuteur privilégié isolé

## Suite

Gestion des paquets et services, catalogue de scripts, MCP lecture et plans,
adaptateurs OCI/Compose, interface légère agnostique, tests de reprise.
