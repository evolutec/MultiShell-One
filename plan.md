# Plan d’implémentation de MultiShell-One

## 1. Objectif du produit

MultiShell-One sera une application Windows écrite en Rust. Elle permettra de définir, prévisualiser, appliquer et restaurer une configuration complète de shell pour chaque combinaison :

- profil de personnalisation ;
- bureau virtuel ;
- écran physique ;
- élément visuel ou fonctionnel du shell.

L’interface devra réunir la lisibilité des Settings de Pilune/RMD et le preview manipulable de DeskSpherePro. Un clic sur un élément du preview ouvrira directement le panneau de réglage correspondant.

Les éléments concernés sont :

- wallpaper ;
- taskbar ;
- icônes du bureau ;
- zone de notification ;
- panneau Start ;
- Pills ;
- Alt+Tab ;
- window layouts ;
- Control Center ;
- plugins et applications épinglées.

Le produit doit fonctionner avec plusieurs écrans, des coordonnées négatives, des DPI différents, des écrans branchés ou débranchés et plusieurs bureaux virtuels Windows.

## 2. Principes non négociables

### 2.1 Séparer les trois états

Le code doit toujours distinguer :

1. **État désiré** : ce que le profil demande.
2. **État observé** : ce que Windows expose actuellement.
3. **Résultat d’application** : ce qui a été appliqué, ignoré, partiellement appliqué ou annulé.

Aucune opération destructive ne doit être déclenchée directement par un composant de preview. Le preview produit une intention ou une modification d’état désiré. L’application passe ensuite par validation, préconditions, journalisation et plan d’application.

### 2.2 Garder le domaine indépendant de Windows

`ms-core` ne doit importer ni API Windows, ni toolkit d’interface, ni accès disque. Toutes les dépendances système doivent passer par des traits définis dans les crates plateforme ou application.

### 2.3 Rendre chaque action réversible

Toute modification du shell devra prévoir :

- un snapshot avant mutation ;
- une sauvegarde des valeurs système concernées ;
- un journal des opérations ;
- une stratégie de rollback ;
- un état explicite si le rollback échoue.

### 2.4 Réimplémenter sans copier du code sous licence incompatible

Les six dépôts analysés sont des références d’architecture et de comportement. Leur code ne doit pas être copié automatiquement.

La provenance de toute implémentation inspirée d’un dépôt externe doit être inscrite dans `docs/PROVENANCE.md`. Aucun code de DeskSpherePro ne doit être repris tant que sa licence n’est pas clairement identifiée.

## 3. Architecture cible du workspace

Le workspace doit évoluer vers les crates suivantes :

```text
MultiShell-One/
├── crates/
│   ├── ms-core/
│   ├── ms-platform-windows/
│   ├── ms-ui/
│   ├── ms-app/
│   ├── ms-test-fixtures/
│   ├── ms-contract-tests/
│   └── ms-renderer-windows/
├── docs/
├── assets/
├── tests/
└── tools/
```

### 3.1 `ms-core`

Responsabilités :

- modèle de domaine ;
- identifiants stables ;
- schéma de configuration ;
- migrations ;
- invariants ;
- validation ;
- commandes et événements ;
- diff entre état désiré et état observé ;
- `ApplyPlan` ;
- erreurs métier ;
- sérialisation indépendante de Windows.

Ce crate doit rester compilable sur Linux et macOS pour permettre les tests rapides.

### 3.2 `ms-platform-windows`

Responsabilités :

- découverte des écrans ;
- DPI, bounds et work areas ;
- bureaux virtuels ;
- fenêtres ;
- DWM thumbnails ;
- capture DXGI ;
- taskbar et AppBar ;
- wallpaper ;
- Shell Tray et UI Automation ;
- registre Windows ;
- processus Explorer ;
- détection des capacités du système.

Chaque intégration doit être derrière un port testable. Les appels Win32 doivent être regroupés dans des modules courts avec conversion immédiate vers des types du domaine.

### 3.3 `ms-ui`

Responsabilités :

- navigation Settings ;
- état de sélection ;
- breadcrumb ;
- preview ;
- halo de sélection ;
- diff avant/après ;
- états `unsupported`, `partial success`, `rollback failed` ;
- formulaires de réglages ;
- commandes UI vers `ms-core`.

Le crate ne doit pas connaître directement les handles Win32. Il doit consommer des snapshots et des modèles de rendu.

### 3.4 `ms-renderer-windows`

Responsabilités prévues :

- fenêtre de preview ;
- rendu Direct2D/DirectWrite ou Windows.UI.Composition ;
- backdrop glass ;
- géométrie DPI-aware ;
- animations ;
- hit-testing ;
- rendu des états désactivés et non supportés.

Ce crate sera ajouté après stabilisation du modèle `ms-ui`. Le choix du renderer doit rester encapsulé pour éviter de propager un toolkit dans tout le workspace.

### 3.5 `ms-app`

Responsabilités :

- démarrage de l’application ;
- chargement et migration des configurations ;
- orchestration des ports ;
- sauvegardes ;
- journalisation ;
- application des plans ;
- restauration après crash ;
- diagnostic ;
- configuration des logs ;
- cycle de vie des fenêtres et services.

### 3.6 `ms-contract-tests`

Responsabilités :

- vérifier que chaque backend respecte les contrats ;
- tester l’idempotence des opérations ;
- valider les transitions d’état ;
- tester les réponses lorsque Windows ne fournit pas une capacité.

## 4. Modèle de domaine à finaliser

### 4.1 Identifiants et version

Remplacer les identifiants expérimentaux par un type stable contenant :

- UUID ou ULID sérialisable ;
- version de schéma ;
- identifiant d’installation lorsque nécessaire ;
- aucune dépendance à l’ordre d’un tableau.

Les identifiants des profils, bureaux, écrans et éléments ne doivent jamais dépendre d’un index de collection.

### 4.2 Profil

Un `Profile` contiendra :

- son identifiant ;
- son nom ;
- ses métadonnées ;
- ses bureaux virtuels ciblés ;
- ses écrans ciblés ;
- ses éléments ;
- ses options d’application ;
- sa date de création et de modification.

Prévoir les modes de liaison :

- profil global ;
- profil lié à un bureau virtuel ;
- profil lié à un écran ;
- profil lié à la paire bureau virtuel/écran ;
- profil de secours.

### 4.3 Écran

Un écran doit contenir :

- device path ;
- nom Windows ;
- empreinte EDID si disponible ;
- résolution ;
- bounds virtuels ;
- work area ;
- orientation ;
- DPI effectif et DPI brut ;
- position primaire ou secondaire ;
- timestamp de dernière observation.

Le matching doit utiliser une stratégie par priorité : device path, empreinte EDID, identifiant stable connu, puis correspondance contrôlée par géométrie. Une correspondance incertaine doit être signalée à l’utilisateur.

### 4.4 Élément

Chaque élément doit contenir :

- identifiant ;
- type ;
- cible profil/bureau/écran ;
- bounds logiques ;
- visibilité ;
- activation ;
- propriétés typées ;
- capacités requises ;
- statut observé ;
- origine de la dernière modification.

Les propriétés doivent éviter une map de chaînes pour les éléments stabilisés. Utiliser des structures typées pour les taskbars, wallpapers, icônes et panneaux. Conserver une zone d’extension pour les plugins.

### 4.5 Taskbar

Créer une configuration typée avec :

- style `FullWidth` ;
- style `Dock` ;
- style `Pill` ;
- style `NotchedPill` ;
- style `Classic` ;
- position ;
- hauteur ;
- largeur minimale et maximale ;
- rayon ;
- marge écran ;
- espacement ;
- opacité ;
- couleur et matériau ;
- mode auto-hide ;
- affichage par écran ;
- contenu épinglé ;
- gestion de la zone de notification ;
- comportement au changement de bureau virtuel.

### 4.6 Wallpaper

Prévoir :

- image fixe ;
- vidéo ou animation future ;
- couleur de secours ;
- mode fill/fit/stretch/center ;
- configuration par écran ;
- configuration par bureau ;
- cache ;
- chemin validé ;
- fallback lorsque le fichier est absent.

Les chemins externes doivent être validés et ne doivent jamais être exécutés.

### 4.7 Plugins et applications

Définir un manifeste versionné pour chaque plugin :

- identifiant ;
- nom affiché ;
- version ;
- éditeur ;
- capacités demandées ;
- commandes exposées ;
- point d’entrée ;
- signature ou hash ;
- permissions ;
- emplacement autorisé.

Le chargement de code tiers doit être désactivé par défaut dans le MVP. La première version peut gérer uniquement des applications épinglées et des widgets déclaratifs.

## 5. Schéma, stockage et migrations

### 5.1 Format principal

Utiliser un format JSON versionné pour le premier cycle. Le document doit inclure `schema_version` et être validé avant chargement.

Stockage prévu :

- configuration active ;
- profils ;
- snapshots ;
- sauvegardes ;
- journal d’application ;
- préférences UI ;
- registre des plugins.

Le chemin de stockage doit utiliser les répertoires Windows adaptés à l’utilisateur et ne doit pas être codé en dur.

### 5.2 Migrations

Implémenter une migration explicite par version :

1. lire la version ;
2. vérifier qu’elle est connue ;
3. migrer vers la version suivante ;
4. valider le résultat ;
5. écrire une copie de sauvegarde ;
6. remplacer le document de manière atomique.

Une migration échouée doit laisser le fichier original intact.

### 5.3 Sauvegardes

Créer des sauvegardes tournantes avant chaque modification persistante. Une sauvegarde doit inclure :

- configuration ;
- version de l’application ;
- version du schéma ;
- timestamp ;
- résumé des capacités observées.

## 6. Preview interactif

### 6.1 Structure visuelle

Le preview doit représenter :

- les écrans avec leur géométrie relative ;
- les bureaux virtuels ;
- les wallpapers ;
- les taskbars ;
- les icônes ;
- la zone de notification ;
- les panneaux et Pills ;
- les éléments masqués ou non supportés.

Il doit afficher un breadcrumb :

```text
Profil / Bureau virtuel / Écran / Élément
```

### 6.2 Interactions obligatoires

Le clic sur un élément doit :

1. sélectionner l’élément ;
2. afficher un halo ou contour ;
3. mettre à jour le breadcrumb ;
4. ouvrir le panneau Settings associé ;
5. charger les valeurs du périmètre sélectionné ;
6. permettre une modification non destructive ;
7. recalculer le diff avant/après.

Prévoir aussi :

- double-clic pour entrer dans un panneau détaillé ;
- glisser-déposer des icônes ;
- redimensionnement des éléments autorisés ;
- zoom du preview ;
- recentrage ;
- sélection d’un autre écran ;
- comparaison avec l’état observé ;
- affichage des éléments non supportés.

### 6.3 Modèle de hit-testing

Le renderer doit produire une liste de cibles avec :

- rectangle en coordonnées logiques ;
- profondeur de rendu ;
- identifiant d’élément ;
- type ;
- état d’interaction.

Le hit-testing doit utiliser les mêmes conversions DPI que le rendu. Il ne doit pas recalculer indépendamment la géométrie.

### 6.4 Diff avant/après

Le preview doit pouvoir afficher :

- état actuel ;
- état désiré ;
- éléments ajoutés ;
- éléments supprimés ;
- propriétés modifiées ;
- capacités manquantes ;
- opérations qui nécessitent Explorer ou une confirmation.

## 7. Interface Settings

Créer une navigation persistante avec :

- recherche globale ;
- profils ;
- bureaux virtuels ;
- écrans ;
- personnalisation ;
- taskbar ;
- wallpaper ;
- icônes ;
- notification ;
- Start ;
- Pills ;
- Alt+Tab ;
- layouts ;
- Control Center ;
- plugins ;
- application et diagnostics.

Chaque panneau doit posséder :

- titre ;
- description courte ;
- valeurs actuelles ;
- valeur héritée ;
- valeur spécifique ;
- état non supporté ;
- bouton reset ;
- aperçu immédiat ;
- validation ;
- undo/redo lorsque la modification est locale.

Les modifications doivent pouvoir être appliquées :

- à l’élément courant ;
- à l’écran courant ;
- au bureau courant ;
- à tous les écrans ;
- à tous les bureaux ;
- au profil entier.

## 8. Découverte Windows en lecture seule

Cette phase doit être terminée avant les mutations.

### 8.1 Moniteurs

Implémenter :

- énumération des moniteurs ;
- device paths ;
- bounds ;
- work areas ;
- DPI ;
- orientation ;
- écran principal ;
- changements de configuration ;
- hot-plug.

Tester les cas suivants :

- écran unique ;
- deux écrans avec DPI différents ;
- écran à gauche avec coordonnées négatives ;
- écran vertical ;
- écran débranché ;
- changement de résolution.

### 8.2 Bureaux virtuels

Créer un port pour :

- énumérer les bureaux ;
- lire leur identifiant ;
- lire leur nom si disponible ;
- connaître le bureau courant ;
- écouter les changements.

Les APIs non documentées doivent être isolées dans un module remplaçable. Les erreurs de build Windows doivent être converties en capacités absentes, pas en crash global.

### 8.3 Fenêtres et shell

Ajouter progressivement :

- énumération des fenêtres visibles ;
- exclusion des fenêtres système ;
- propriétaire de fenêtre ;
- bureau virtuel associé ;
- bounds ;
- état minimisé/maximisé ;
- présence d’une miniature DWM.

## 9. Application des changements

### 9.1 Construction d’un `ApplyPlan`

Le plan doit être construit à partir :

- du profil validé ;
- du snapshot observé ;
- des capacités disponibles ;
- des préconditions ;
- des changements demandés.

Le plan doit être déterministe. Il doit trier les opérations selon un ordre stable et documenté.

Ordre recommandé :

1. vérifier les préconditions ;
2. créer le snapshot et la sauvegarde ;
3. préparer les ressources ;
4. appliquer les wallpapers ;
5. appliquer les éléments visuels non système ;
6. préparer les taskbars ;
7. appliquer les taskbars ;
8. synchroniser les panneaux ;
9. vérifier l’état observé ;
10. enregistrer le résultat.

### 9.2 Idempotence

Relancer le même plan dans le même état doit produire zéro mutation inutile. Chaque opération doit comparer l’état observé à l’état désiré avant d’écrire.

### 9.3 Résultats

Définir les résultats suivants :

- `Applied` ;
- `AlreadyApplied` ;
- `Unsupported` ;
- `PartialSuccess` ;
- `PreconditionFailed` ;
- `RolledBack` ;
- `RollbackFailed` ;
- `Failed`.

Chaque résultat doit contenir un message utilisateur, un message de diagnostic et un identifiant d’opération.

## 10. Taskbar et Explorer

La taskbar est la zone la plus risquée. Elle doit être implémentée après le modèle et la découverte.

Étapes :

1. observer la taskbar native sans la modifier ;
2. sauvegarder les paramètres détectés ;
3. créer une fenêtre de test non interactive ;
4. créer une taskbar expérimentale sur un écran dédié ;
5. gérer AppBar et réservations d’espace ;
6. ajouter le mode FullWidth ;
7. ajouter Dock et Pill ;
8. ajouter NotchedPill ;
9. ajouter Classic ;
10. gérer plusieurs taskbars ;
11. gérer auto-hide ;
12. gérer restauration après arrêt ;
13. tester Explorer redémarré ou fermé ;
14. ajouter le rollback automatique.

La taskbar native ne doit pas être supprimée ou masquée dans le MVP sans une sauvegarde vérifiée et une procédure de restauration accessible hors de l’application.

## 11. Zone de notification et panneaux système

La zone de notification doit commencer en mode observation :

- détection de la taskbar ;
- détection de la zone de notification ;
- lecture des dimensions ;
- état de capacité.

Le proxy UI Automation ne doit être activé qu’après validation des permissions et du comportement selon les builds Windows.

Les panneaux Start, Quick Settings, Control Center et Alt+Tab doivent d’abord être implémentés comme previews et modèles de configuration. Leur remplacement système doit être séparé et optionnel.

## 12. Sécurité et fiabilité

### 12.1 Entrées utilisateur

Valider :

- chemins de fichiers ;
- arguments d’application ;
- identifiants de plugins ;
- URLs éventuelles ;
- tailles de ressources ;
- valeurs numériques ;
- coordonnées et dimensions.

Ne jamais exécuter une commande construite depuis une chaîne de profil sans validation structurée.

### 12.2 Secrets et logs

Les logs ne doivent pas contenir :

- tokens ;
- chemins contenant des secrets ;
- arguments complets lorsqu’ils peuvent contenir des données privées ;
- contenu de fichiers de configuration externe.

Ajouter un mode diagnostic exportable avec anonymisation des noms d’utilisateur et chemins.

### 12.3 Crash recovery

Au démarrage :

1. détecter une application précédente interrompue ;
2. lire le journal non terminé ;
3. proposer ou exécuter la restauration ;
4. vérifier l’état du shell ;
5. marquer le journal comme résolu.

## 13. Tests à écrire

### 13.1 Tests unitaires

Tester :

- validation de schéma ;
- migrations ;
- identifiants dupliqués ;
- matching d’écrans ;
- coordonnées négatives ;
- conversions DPI ;
- hit-testing ;
- héritage de configuration ;
- diff avant/après ;
- ordre déterministe des plans ;
- idempotence.

### 13.2 Tests d’intégration

Tester avec des fixtures :

- profil minimal ;
- plusieurs écrans ;
- plusieurs bureaux ;
- taskbar par écran ;
- élément non supporté ;
- application partielle ;
- échec de rollback ;
- écran disparu ;
- plugin invalide.

### 13.3 Tests Windows

Sur Windows réel ou runner Windows :

- découverte des écrans ;
- DPI par écran ;
- bureaux virtuels ;
- capture DXGI ;
- thumbnails DWM ;
- taskbar et AppBar ;
- UI Automation ;
- redémarrage d’Explorer ;
- arrêt brutal pendant application ;
- reprise après redémarrage.

### 13.4 Tests visuels

Créer des snapshots de rendu pour :

- écran unique ;
- multi-écrans ;
- écran vertical ;
- taskbar Pill ;
- taskbar NotchedPill ;
- état disabled ;
- état unsupported ;
- sélection et halo ;
- comparaison avant/après.

## 14. Observabilité et diagnostic

Ajouter une journalisation structurée avec :

- timestamp ;
- niveau ;
- composant ;
- identifiant de profil ;
- identifiant d’opération ;
- capacité concernée ;
- durée ;
- résultat.

Créer une vue Diagnostics contenant :

- version de l’application ;
- version Windows ;
- build Windows ;
- écrans détectés ;
- bureaux détectés ;
- capacités ;
- dernier plan appliqué ;
- dernier rollback ;
- logs exportables.

## 15. Packaging et distribution

Prévoir :

- build debug ;
- build release ;
- signature des binaires ;
- hash des artefacts ;
- installateur ;
- désinstallation propre ;
- restauration de la taskbar ;
- démarrage automatique optionnel ;
- migration de version ;
- canal de test séparé.

L’application ne doit pas demander les droits administrateur dans le MVP sauf fonctionnalité qui l’exige clairement. Toute élévation doit être expliquée et limitée.

## 16. CI et qualité du dépôt

Configurer :

- `cargo fmt --all -- --check` ;
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` ;
- `cargo test --workspace` ;
- audit des dépendances ;
- vérification de licence ;
- build Windows ;
- génération des artefacts ;
- vérification de l’absence de fichiers sensibles.

Chaque pull request doit préciser :

- les crates modifiées ;
- les capacités Windows touchées ;
- le plan de rollback ;
- les tests exécutés ;
- les changements de schéma ;
- la provenance éventuelle d’une inspiration externe.

## 17. Séquencement des livrables

### Phase 0 — Fondations

État actuel : commencée.

- [x] créer le workspace Rust ;
- [x] créer `ms-core` ;
- [x] créer `ms-platform-windows` ;
- [x] créer `ms-ui` ;
- [x] créer `ms-app` ;
- [x] créer `ms-test-fixtures` ;
- [x] ajouter le registre de provenance ;
- [x] ajouter les premiers tests ;
- [ ] ajouter CI et clippy strict.

### Phase 1 — Domaine versionné

- [x] stabiliser les identifiants avec un UUID textuel canonique au lieu de nombres JSON ;
- [ ] finaliser les structures typées ;
- [x] ajouter les migrations du schéma 1 et 2 vers le schéma UUID 3 ;
- [x] ajouter les commandes et événements ;
- [x] ajouter le diff entre éléments désirés et observés (`Unobserved` lorsque le backend ne fournit pas encore d'observation) ;
- [x] ajouter une traduction stable des erreurs de validation en code, message utilisateur et détail de diagnostic ;
- [x] ajouter les fixtures multi-écrans, coordonnées négatives et DPI mixtes ;
- [ ] ajouter les tests de contrat.

Critère de sortie : un profil peut être chargé, validé, migré, comparé à un snapshot et transformé en plan déterministe sans Windows.

### Phase 2 — Persistance

- [ ] choisir le répertoire de données ;
- [ ] implémenter sauvegarde atomique ;
- [ ] implémenter backups tournants ;
- [ ] implémenter restauration manuelle ;
- [ ] implémenter recovery après crash ;
- [ ] ajouter le journal d’application.

Critère de sortie : une configuration corrompue ou interrompue peut être restaurée sans perte du dernier fichier valide.

### Phase 3 — Découverte Windows

- [ ] énumérer les écrans ;
- [ ] lire DPI, bounds et work areas ;
- [ ] calculer les empreintes ;
- [ ] énumérer les bureaux virtuels ;
- [ ] détecter le bureau courant ;
- [ ] détecter les fenêtres ;
- [ ] exposer les capacités ;
- [ ] ajouter les tests Windows.

Critère de sortie : l’application affiche un snapshot fiable sans modifier le système.

### Phase 4 — Preview et Settings

- [ ] choisir le toolkit de rendu ;
- [x] créer la fenêtre preview ;
- [x] afficher les écrans ;
- [x] afficher les bureaux ;
- [x] afficher les éléments ;
- [x] ajouter hit-testing ;
- [x] ajouter halo et breadcrumb ;
- [x] ajouter Settings avec recherche ;
- [x] ajouter l’héritage des éléments du profil vers chaque couple bureau/écran, avec remplacement local et retour à l’héritage ;
- [x] ajouter diff avant/après pour l’élément sélectionné, avec état Windows non observé explicite ;
- [x] exposer les capacités `unsupported` et `partial` dans les panneaux selon le snapshot observé ;
- [ ] exposer les résultats `PartialSuccess` des plans d’application ;

Critère de sortie : l’utilisateur peut sélectionner chaque élément dans le preview et modifier l’état désiré sans toucher au shell réel.

### Phase 5 — Première application réversible

- [ ] appliquer les wallpapers ;
- [ ] appliquer les icônes ;
- [ ] appliquer les éléments de preview locaux ;
- [ ] vérifier les préconditions ;
- [ ] journaliser avant mutation ;
- [ ] vérifier après mutation ;
- [ ] restaurer en cas d’échec.

Critère de sortie : les premières mutations sont idempotentes, journalisées et réversibles.

### Phase 6 — Taskbar expérimentale

- [ ] observation de la taskbar native ;
- [ ] host par écran ;
- [ ] FullWidth ;
- [ ] Dock ;
- [ ] Pill ;
- [ ] NotchedPill ;
- [ ] Classic ;
- [ ] auto-hide ;
- [ ] notifications ;
- [ ] restauration Explorer ;
- [ ] recovery après crash.

Critère de sortie : une taskbar expérimentale peut être activée sur un environnement de test et restaurée automatiquement.

### Phase 7 — Panneaux et plugins

- [ ] Start ;
- [ ] Pills ;
- [ ] Alt+Tab ;
- [ ] window layouts ;
- [ ] Control Center ;
- [ ] notification area ;
- [ ] applications épinglées ;
- [ ] widgets déclaratifs ;
- [ ] manifeste de plugin ;
- [ ] permissions ;
- [ ] signature et hash.

Critère de sortie : chaque panneau dispose d’un modèle, d’un preview, d’un réglage et d’un état de capacité explicite.

### Phase 8 — Durcissement

- [ ] tests DPI et hot-plug ;
- [ ] tests Explorer ;
- [ ] tests crash recovery ;
- [ ] tests visuels ;
- [ ] audit des dépendances ;
- [ ] audit de licence ;
- [ ] logs anonymisés ;
- [ ] accessibilité clavier ;
- [ ] navigation sans souris ;
- [ ] performance du preview.

### Phase 9 — Release candidate

- [ ] packaging ;
- [ ] signature ;
- [ ] installateur ;
- [ ] migration depuis une version précédente ;
- [ ] documentation utilisateur ;
- [ ] procédure de secours ;
- [ ] build Windows reproductible ;
- [ ] validation sur plusieurs versions de Windows ;
- [ ] publication du changelog.

## 18. Critères d’acceptation finaux

MultiShell-One sera considéré comme complet lorsque :

1. un utilisateur peut créer plusieurs profils ;
2. chaque profil peut cibler plusieurs bureaux virtuels ;
3. chaque bureau peut avoir une configuration différente par écran ;
4. le preview représente les écrans avec leur géométrie réelle ;
5. un clic sur un élément ouvre le panneau correspondant ;
6. les taskbars proposent FullWidth, Dock, Pill, NotchedPill et Classic ;
7. les wallpapers, icônes et zones de notification sont configurables ;
8. les panneaux Start, Pills, Alt+Tab, layouts et Control Center ont un modèle de configuration ;
9. les éléments non supportés sont visibles et expliqués ;
10. chaque application de changement est validée, journalisée et idempotente ;
11. un échec déclenche une restauration ou expose clairement `RollbackFailed` ;
12. les configurations sont migrables et sauvegardées ;
13. l’application fonctionne avec plusieurs écrans et DPI ;
14. les plugins et applications sont contrôlés par manifeste et capacités ;
15. les tests domaine, UI, Windows et visuels passent sur la build publiée.

## 19. Ordre de travail recommandé maintenant

1. Finaliser les types du domaine et les identifiants stables.
2. Ajouter migrations, persistance et snapshots.
3. Ajouter les fixtures multi-écrans et les tests de matching.
4. Implémenter la découverte Windows en lecture seule.
5. Choisir et encapsuler le renderer Windows.
6. Construire le preview et les Settings sans mutation système.
7. Ajouter wallpaper et icônes comme premières opérations réversibles.
8. Prototyper la taskbar sur un environnement de test isolé.
9. Ajouter les panneaux puis les plugins déclaratifs.
10. Durcir, tester, packager et documenter avant toute activation par défaut du remplacement du shell.
