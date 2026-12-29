# MultiShell-One

MultiShell-One est un shell Windows expérimental en Rust qui combine un preview interactif des bureaux virtuels et une interface Settings inspirée de Pilune/RMD et DeskSpherePro.

## État du projet

Le dépôt commence par un contrat de domaine pur et une découverte Windows en lecture seule. Le preview est conçu pour sélectionner un élément directement — wallpaper, taskbar, icônes, zone de notification, Start, Pills, Alt+Tab, layouts, Control Center ou plugin — puis ouvrir la section de réglage correspondante.

Le projet distingue explicitement :

- l’état désiré (`ms-core`) ;
- l’état observé (`Snapshot`) ;
- le résultat d’application (`ApplyPlan`, puis futures opérations idempotentes et réversibles).

## Architecture

- `ms-core` : modèle versionné, invariants, validation et plans déterministes ;
- `ms-platform-windows` : ports Win32/DWM/bureaux virtuels/écrans, en lecture seule au départ ;
- `ms-ui` : modèle de preview et navigation Settings sans dépendance de toolkit ;
- `multi-shell-one` : orchestration et diagnostic runtime.

## Références analysées

Les dépôts `WinRust`, `RMD`, `DeskSpherePro`, `smooth`, `Lucent-Obsidian` et `BalamShell-Taskbar` ont servi de références comportementales et architecturales. Aucun code n’est copié dans ce dépôt. Les licences GPL, MIT/Apache et la licence non identifiée de DeskSpherePro sont suivies dans [`docs/PROVENANCE.md`](docs/PROVENANCE.md).

## Développement

```bash
cargo test --workspace
cargo run -p multi-shell-one
```

La cible finale est Windows ; l’exécution hors Windows conserve un diagnostic explicite et ne simule pas une découverte système.

Sous Windows, `cargo run -p multi-shell-one` démarre une taskbar de développement par écran, sans réserver de zone de travail. Son bouton « Config » ouvre la fenêtre de personnalisation avec le preview interactif du bureau.
