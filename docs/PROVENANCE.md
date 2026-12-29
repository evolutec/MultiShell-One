# Registre de provenance

## Règle

MultiShell-One est une réimplémentation indépendante. Les dépôts étudiés servent à comparer des comportements, des contrats et des risques ; aucun fichier source n’est importé automatiquement.

## Références

| Référence | Usage de l’analyse | Licence observée | Décision |
|---|---|---|---|
| WinRust | séparation common/plugins, settings, rollback, Alt+Tab/tray | MIT OR Apache-2.0, notices tierces | Pas de copie directe ; audit fichier par fichier avant éventuelle inspiration de code permissif |
| RMD | architecture core/platform/ui/app, écrans, taskbar, layouts, Control Center Windows 11, luminosité par écran et tray caché | GPL-3.0-or-later | Réimplémentation indépendante ; seules les géométries, états et comportements observés servent de référence |
| DeskSpherePro | profils par bureau, preview interactif, multi-écrans | Licence non clairement identifiée | Aucun code ni ressource copié |
| smooth | séparation shell/compose/motion, géométrie pure, restauration | GPL-3.0-only pour l’application, composants séparés permissifs | Réimplémentation indépendante |
| Lucent-Obsidian | settings versionnés, glass, capture DXGI, taskbar | MIT | Inspiration architecturale ; pas de copie directe |
| BalamShell-Taskbar | taskbar, tray, thumbnails, glass, guards | GPL-3.0 pour la majorité, composants motion/shapes/compose permissifs | Réimplémentation indépendante |
| winvd 0.0.49 | énumération en lecture seule des bureaux virtuels Windows 11 24H2 build 26100.2605+ ; GUID, nom et bureau courant | MIT | Dépendance ciblée Windows ; capacité exposée uniquement après validation de la liste, des GUID et du bureau courant |

## Licence cible initiale

Le workspace déclare `MIT OR Apache-2.0` pour conserver une base permissive. Cette décision pourra être révisée avant l’ajout de composants provenant d’une source sous copyleft.
