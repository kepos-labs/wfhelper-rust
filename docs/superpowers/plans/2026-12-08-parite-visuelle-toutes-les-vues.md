# Parité visuelle de toutes les vues de WFHelper Rust

> Appliquer les lots dans des branches de travail isolées lorsque des fichiers risquent de se chevaucher. Confier l’intégration des composants communs et la recette finale à un seul responsable. Utiliser `superpowers:subagent-driven-development` pour les lots indépendants ou `superpowers:executing-plans` pour l’intégration.

**Objectif.** Retrouver dans WFHelper Rust la présentation et les parcours de la référence Electron, de l’ouverture de l’application aux fenêtres et overlays atteignables depuis ses vues.

**Architecture.** Svelte 5, Tauri 2 et Rust. Reprendre les petits composants de présentation, les styles et les ressources de la référence quand leur licence et leurs dépendances le permettent. Passer les données et actions par les interfaces Tauri en place. Utiliser le [guide du dépôt](../../parite-visuelle.md) comme procédure de recette et l’[audit de réutilisation](2026-12-07-electron-reuse-audit.md) pour retrouver les sources et scénarios.

## 0. Référence et point de départ

- [ ] Figer Electron au SHA `06fa689715b0488eb6345b3b1649425cd5a268c8`. Partir du registre `src/lib/viewRegistry.ts`, ouvrir les parcours dans Electron et noter tout écart entre la version exécutée et les captures demandées. Pour le repli initial de Monde et l’ordre de navigation, la demande explicite et les captures du projet priment.
- [ ] Préserver le candidat local `rust/mastery-visual`, base `ee1925f3` avec le lot Monde, Syndicats et Maîtrise déjà appliqué dans la copie de travail. Inspecter et inventorier les différences avant d’intégrer ce lot. Choisir ensuite une base commune avec ascendance et diff vérifiés. Au relevé du 8 décembre, `origin/rust/test-electron-reuse` était à `122d3604` et `origin/main` à `8908f4f4`. Recontrôler les refs au moment de l’intégration.
- [ ] Construire la matrice en partant des **15 onglets du registre Electron**, de l’assistant de démarrage et des fenêtres annexes visibles. Pour chaque entrée, relever sous-vues, sections, ordre, filtres, sélecteurs, états, modales, raccourcis et persistance. Vérifier les accès indirects, dont Ressources rendu dans Inventaire par `ResourcesView.svelte`.
- [ ] Choisir des jeux synthétiques communs avec identifiants, stocks, prix et horloge identiques. Utiliser `e2e/offlineScenario.ts` et les fixtures existantes. Relever les mêmes largeurs utiles CSS, zoom, langue disponible dans les deux builds, thème et position de défilement. Refaire une passe sur les chaînes françaises longues. Garder les captures et profils personnels hors de Git.

## 1. Composants communs et fermeture du premier lot

- [ ] **Cadre commun.** Comparer la barre latérale, les onglets, les filtres, les cartes, les en-têtes, les dialogues, la barre d’état et les fenêtres détachées. Reprendre les tokens de `src/styles/tokens.css`, les icônes de référence regroupées dans `src/lib/navIconUrls.js` par le lot local et les polices existantes avec leurs avis de licence. Consolider ce qui est déjà dans `tauri-desktop/src/{App.svelte,style.css,electronAppearance.css,SegmentedControl.svelte}`. Vérifier ouverture à la bonne vue, rail étroit, sidebar personnalisée au redémarrage, navigation clavier et retour de focus. Références `e2e/{tab-persistence,text-scale-layout,layout-filter-bars,popout-modals}.spec.ts`.
- [ ] **Monde.** Comparer Vue d’ensemble, Arbitrages, Quotidien/Hebdo et Baro dans `WorldView.svelte` et `tauri-desktop/src/{World,WorldTracker,Arbitrations,Baro}.svelte`. Fermer les écarts de contrôles, densité et détails des trois sous-vues. Garder le repli initial demandé, le Circuit dans sa propre section et les échéances longues en jours. Vérifier à deux largeurs le passage 5 → 2 cartes, les colonnes, l’édition des rappels, le suivi des tâches, l’ouverture d’une fiche objet ou relique depuis une prime et Échap. Références `e2e/{world-overview,world-dailies,baro-planner}.spec.ts`.
- [ ] **Syndicats.** Comparer `SyndicatesView.svelte` et `tauri-desktop/src/{Syndicates,SyndicateSacrificeDetail}.svelte`. Aligner les indicateurs de réputation, le détail du sacrifice, l’arbre et les contrôles visibles. Exercer un rang maximal et deux objectifs de deux paliers consommant le même Forma. Vérifier la répartition du stock, le total, le zéro et l’inconnu, le passage à une colonne, la persistance et le retour du focus. Référence `e2e/syndicates.spec.ts`.
- [ ] **Maîtrise.** Comparer Collection, Feuille de route, Objectifs, Codex et Incarnon dans `MasteryView.svelte` et `tauri-desktop/src/Mastery.svelte`. Interroger le même instantané dans les deux builds et isoler par ID l’écart de dénominateur, de catégorie ou de statut. Porter la navigation des composants depuis la carte et le défilement continu avec coût mesuré. Comparer les contrôles de cotation, les besoins communs, le profil Codex, les sélecteurs d’adaptateur et les éclats. Vérifier filtres fixes, épinglage, XP, rang, rechargement et fiche à la même largeur. Références `e2e/{mastery-breakdown,mastery-roadmap,mastery-subsumed,codex-recovery,incarnon-tracker}.spec.ts`.

## 2. Parcours inventaire et reliques

Les chemins Electron sont sous `src/views/`, les chemins Rust de la deuxième colonne sous `tauri-desktop/src/`. Chaque ligne est un lot vérifiable.

| Vue Electron | Entrée Rust | Travail et preuve attendue |
| --- | --- | --- |
| Dashboard `DashboardView.svelte` | `Dashboard.svelte`, widgets existants | Comparer widgets, ordre initial, disposition, état sans inventaire et raccourcis. Personnaliser puis relancer, vérifier que les raccourcis ouvrent les bons sous-onglets. Rejouer `dashboard.spec.ts`. |
| Inventaire `InventoryView.svelte` | `Inventory.svelte`, `PetGenetics.svelte`, `PersonalLoadouts.svelte` | Comparer catégories, Ressources, cartes et liste, ensembles, dépôt de stock, détails, animaux et configurations accessibles. Vérifier qu’un filtre et un tri conservent les mêmes IDs, que la fiche revient à la carte et que les pièces réservées n’apparaissent pas vendables. Rejouer `inventory-card-art`, `inventory-full-sets`, `inventory-safe-to-sell` et `pet-genetics`. |
| Fonderie `FoundryView.svelte` | `Foundry.svelte` | Comparer grilles, onglets, filtres de fabrication, fiche et arbre. Vérifier Yareli avec les trois sous-schémas, puis retirer et rétablir un schéma. Rejouer `foundry-warframe-set-chain` et `foundry-buildable-sets`, plus le stock commun de deux objectifs. |
| Reliques `RelicsView.svelte` | `App.svelte` (branche Reliques), `RelicDetail.svelte`, `relicSort.js`, `relicMath.js` | Comparer ères, sélecteurs, cartes à six récompenses, raffinement, stock, chances, escouade et disposition. Vérifier les valeurs estimées sur le même cache, l’ordre des six objets, la différence entre prix inconnu et zéro, l’ouverture de la fiche et le retour au même filtre. Rejouer `relic-view-switch`, `relic-reward-order`, `relic-owned-sort`. |
| Wiki `WikiView.svelte` | `Wiki.svelte` | Comparer les trois modes objet, lieu et ennemi, les résultats et le panneau de provenance. Suivre un objet depuis Inventaire ou Monde, vérifier son ID, la table de butin et le retour. Rejouer `wiki-spawn-panel` et `drop-acquisition`. |

## 3. Prix, données et suivi

| Vue Electron | Entrée Rust | Travail et preuve attendue |
| --- | --- | --- |
| Statistiques `StatsView.svelte` | `History.svelte` en mode `stats`, `HistoryChart.svelte` | Comparer graphiques, périodes, unités, imports et infobulles. Rejouer `stats-year-timeframe` et `stats-aleca-import` avec une date limite et une valeur nulle. |
| Marché `MarketView.svelte` | `Market.svelte`, `MarketHistory.svelte` | Comparer recherche, variantes, offres, graphiques et alertes. Vérifier depuis la fiche d’inventaire l’ouverture du bon objet et le filtrage sur la variante. Recetter le cache VPS frais, expiré et indisponible. Exercer les actions connectées sur données simulées, avec mutations de compte et annonces réelles hors périmètre. Rejouer `market`, `order-variants`, `market-alert-editor`. |
| Analyse des échanges `MarketAnalysisView.svelte` | `History.svelte` en mode `trades` | Comparer registre, période, ventilation et graphiques. Importer le même jeu de transactions fictives, vérifier les totaux FIFO et une donnée de coût manquante après redémarrage. Rejouer `market-analysis` et `stats-trade-ledger`. |
| Rivens `RivensView.svelte` | `Rivens.svelte` | Comparer cartes, voilés, filtres, rang, jet, note et détail. Rejouer `rivens-cards`, `riven-inventory-rank` et le corpus de jets `tests/fixtures/riven/roll-scan-replay.json`. |
| Analyse de partie `ArbiAnalyzeView.svelte` | `Activity.svelte`, `ArbitrationReplay.svelte`, composants `ProfitTaker*` | Comparer calendrier ou historique, fiches, résumés, graphiques et comparaisons Arbitrages/Profit-Taker. Rejouer un journal inédit sur un profil fictif et vérifier tri, nombre de rotations, chronologie et temps. Références `arbi-summary-grid` et `profit-taker-analytics`. |
| Missions `MissionsView.svelte` | `Activity.svelte` en `missionMode`, `MissionReplay.svelte` | Comparer liste, filtres, détail d’une mission, récompenses et sources. Vérifier durée d’un journal connu, accès au Wiki et conservation après redémarrage. Rejouer `missions-view`. |
| Réglages `SettingsView.svelte` | `Settings.svelte`, `SidebarSettings.svelte` | Comparer l’organisation, les contrôles, les favoris de navigation, le thème, l’échelle et les langues. Vérifier import/export de préférences, migration et indépendance entre langue d’interface et langue des objets. Rejouer `settings-layout`, `customization-transfer`, `game-language`. |

## 4. Démarrage, fenêtres et overlays

- [ ] **Assistant initial.** Comparer `SetupView.svelte` et `InventorySetup.svelte`. Recetter le premier lancement, le retour arrière, chaque source prévue par plateforme, un JSON invalide, le démarrage sans inventaire et la reconnexion depuis Réglages. Utiliser les modes existants et des fichiers de recette. Vérifier que les vues publiques fonctionnent avant l’import et que les quantités inconnues sont indiquées comme telles. Référence `e2e/setup-wizard.spec.ts`.
- [ ] **Fenêtres annexes.** Faire l’inventaire des entrées publiques dans `src/components/Sidebar.svelte` et les vues qui déclenchent un détachement ou une notification. Comparer les fenêtres atteignables et leurs actions, y compris les liens d’aide là où ils existent. Vérifier ouverture unique, titre, persistance de la géométrie, retour vers la vue source, clavier et absence de doublons. Références `e2e/{popout-sections,notification-history,community-links}.spec.ts`.
- [ ] **Overlays.** Comparer réglages, aperçu et rendu réel de la sélection de reliques, des récompenses, des Rivens et des Arbitrages. Réutiliser les commandes de `tauri-desktop/src-tauri/src/overlay_view.rs` et le corpus existant. Vérifier annulation puis réouverture du sélecteur. Rejouer de une à quatre cartes, tailles et échelles variées, FR/EN, réussite partielle, ambiguïté et fermeture. Associer chaque récompense et chaque bloc au rectangle détecté. Garder le contrôle de déclenchement dans Warframe comme preuve distincte lorsqu’un scénario en jeu est disponible. Références `e2e/{reward-alignment,reward-preview,overlay-interaction,overlay-lang-windows}.spec.ts`.

## 5. Recette et clôture

- [ ] Pour chaque ligne des lots 1 à 4, lier dans la note de recette la source Electron, la paire de captures au même état et les résultats des interactions. Exercer le rendu large, la fenêtre étroite de part et d’autre du seuil, le clavier et l’état avec ou sans données concerné. Sur les vues longues, comparer aussi la partie sous la ligne de flottaison. Classer chaque scénario `conforme`, `écart constaté`, `écart demandé` ou `non vérifié`.
- [ ] Exécuter `npm run build` et les tests Node ciblés dans `tauri-desktop`, les tests Rust verrouillés côté Tauri et cœur si concernés, puis `git diff --check`. Utiliser les recettes existantes de `.github/workflows/tauri-windows.yml` et `tauri-linux.yml`, et les scripts `tauri-desktop/scripts/smoke-windows-inventory.mjs` et `smoke-linux-desktop.py`. Vérifier les paquets Windows NSIS, Linux DEB et AppImage sur le même SHA, avec contrôles après mise à jour et inventaire isolé. Si la CI est utilisée, pousser uniquement sur la branche de test convenue.
- [ ] Comparer taille des paquets, mémoire privée au repos et avec le même inventaire chargé, et temps d’ouverture de vues lourdes avec le candidat Rust de départ. Utiliser le même type de build et la même plateforme. Expliquer les régressions mesurées et corriger celles introduites par ce chantier.
- [ ] Fermer les écarts constatés ou les faire accepter explicitement. Les preuves synthétiques, empaquetées et en jeu gardent leur statut propre. Le /goal reste ouvert tant qu’une vue ou une plateforme requise manque de preuve, ou qu’un écart requis reste à corriger. Aucune release ni promotion de `main` dans ce chantier.

## Relevé du premier lot intégré

Changements locaux sur `rust/mastery-visual`, base `ee1925f3`. Captures synthétiques et recettes locales sur D:. Les cases de clôture ci-dessus restent ouvertes.

| Parcours | Vérifié dans ce passage | Encore ouvert |
| --- | --- | --- |
| Cadre commun et Statistiques | Barre latérale unique, rail étroit, redimensionnement à la souris et au clavier, largeur enregistrée, onglet courant, barre d’état et contrôle de version réutilisé. Historique/Profil revient sur la dernière vue, y compris au redémarrage. | Historique des notifications, fenêtres annexes, contrôles et disposition des graphiques Statistiques. |
| Monde | Prix d’une visite Baro distinct du prix courant, filtres, tâches quotidiennes persistées, fiche du Circuit et du vendeur, horaire et rappel d’Arbitrage. | Critères précis des nœuds implicitement sélectionnés, détails d’historique, pagination et notifications de plateforme. |
| Syndicats | Fiche avec aperçu Baro et stock mis à jour sans fermeture. Mesures des cartes et du récapitulatif appariées. | Présentation des plafonds et de la protection du stock, parité visuelle native. |
| Maîtrise | Catalogue hors ligne comparé à la référence et écarts par ID isolés. Défilement à rendu borné, pastilles par composant, fiche chargée sur l’ID exact et retour du focus. | Comparer aussi un même instantané réel sur les deux versions. Terminer l’agencement et les contrôles des autres sous-vues. |
| Tableau de bord, Inventaire, Fonderie | Panneaux adaptatifs, onglets et filtres, cartes de fabrication, parcours vers les composants. | Paires Electron/Rust, détails des filtres, interactions de personnalisation du tableau de bord. |
| Reliques et Wiki | Six récompenses dans l’ordre, raffinement et retour du focus, filtres overlay transmis et restaurés. Wiki, trois modes, panneau d’apparition et recherche temporisée. | Captures appariées, écarts des filtres et du détail, contrôles d’overlay en jeu. |

Justificatifs hors dépôt sous `D:/Temp/` avec les préfixes `wfhelper-parite-sidebar`, `wfhelper-world-parity`, `wfhelper-syndicates-pair-yEh7fA`, `wfhelper-mastery-window-parts`, `wfhelper-parite-reliques`, `wfhelper-dashboard-tauri` et `wfhelper-wiki-tauri`. Build local WebView2 et recette sur bureau de test isolé réussis, avec inventaire synthétique, recettes de Rhino, relique, icônes de navigation et redimensionnement. 197 tests Node, 278 tests Tauri exécutés et 100 tests du cœur réussis. Les recettes des paquets doivent être rattachées au commit qui les exécute.


## Candidat local suivant

Référence Electron recompilée depuis un worktree détaché à `06fa6897`, sur D:. Le même candidat Tauri local a été compilé et ouvert dans WebView2 avec un inventaire de recette. Les paquets et les scénarios Warframe gardent leur propre statut.

| Parcours | Preuve locale | Écart ou preuve encore ouverte |
| --- | --- | --- |
| Marché public | Recherche clavier, ordres par côté, statut, rang et variante, prix par unité/lot, copie simulée, retour du focus, séries et alerte locale. Comparaison des ordres et statistiques sous Windows. | Actions connectées Achat/Vente/Rivens, profils, agrégat Ayatan et séries chandeliers/Donchian. |
| Statistiques et Analyse des échanges | Période de 365 jours, zéro préservé, infobulle et retour du focus, ressource persistée, import annulé ou confirmé, correction du registre et quantités FIFO. Captures larges et étroites. | Valeur de revente, classement global et catégories personnalisées. |
| Rivens | Cartes complètes et compactes, regroupement des voilés, défi avec zéro, filtre de grade, simulation de rang et fermeture au clavier. | Finder, actions de copie propres à Electron, paires de captures et mesures de défilement. |
| Missions et Analyse de partie | Dernière mission, récompenses groupées, filtres, ouverture au clavier, six indicateurs Arbitrages et comparaison de relevés. | Chronologies détaillées des drones, séparation Historique/Analyse de Profit-Taker, paires de captures et recette après redémarrage. |
| Réglages | Rubriques persistantes, thème et échelle, édition de la barre latérale, fermeture de l’aperçu en quittant Overlays, retour du sélecteur d’inventaire. | Rubriques Général et Notifications, options de personnalisation avancées et comparaison complète de la mise en page. |
| Assistant de premier lancement | Choix d’apparence et de source, retour arrière, annulation du sélecteur, refus d’un fichier invalide, position du panneau de reliques et accès sans inventaire. Scénarios Windows et Linux simulés. | Téléchargement du helper dans l’assistant, collecte directe Linux, affichage multilingue et étapes propres à la référence. Le scénario de transition Electron a terminé avec un code 134 à la fermeture du banc, après les deux contrôles d’apparence réussis. |

Les preuves synthétiques restent sur D: sous `D:/Temp/`, avec les répertoires ou préfixes `wfhelper-market-pair-`, `wfhelper-history-parity`, `wfhelper-rivens-tauri-`, `wfhelper-missions-tauri-`, `wfhelper-activity-tauri-`, `wfhelper-reference-settings-tests`, `wfhelper-reference-setup-tests`, `wfhelper-tauri-settings-` et `wfhelper-tauri-setup-`.

La recette WebView2 ouvre les vues ajoutées, puis vérifie aussi la navigation, la Collection Maîtrise, les composants de Rhino et une relique à partir du backend Rust. Marché, Rivens et les deux composants d’historique n’émettent aucune requête de module au démarrage. Le JavaScript de l’entrée passe de 294,01 à 223,32 kB gzip avec le chargement à l’ouverture. Ce relevé compare deux builds locaux du même lot et ne mesure pas la RAM du paquet final.

La suite locale compte 199 tests JavaScript, 278 tests Tauri et 100 tests du cœur réussis. Quatre relectures OCR Windows hors jeu ont aussi réussi explicitement, pour l’image vide, les titres français et anglais, l’ordre des captures publiques et le comptage des cartes sur cinq échelles. Les captures privées et le jeu en direct ne font pas partie de cette recette.


Comparaison Windows des binaires optimisés, trois démarrages alternés par candidat, même instantané synthétique et nouveau profil WebView2 à chaque fois. Relevés de mémoire privée engagée avec l’inventaire ouvert, après le passage sur Maîtrise.

| Mesure | Base Git `ee1925f3` | Candidat local | Évolution |
| --- | ---: | ---: | ---: |
| Installateur NSIS non signé | 7,55 Mio | 9,01 Mio | +1,46 Mio |
| Mémoire privée du processus Rust | 22,2 Mio | 22,1 Mio | −0,1 Mio |
| Mémoire privée de tout l’arbre WebView2 inclus | 261,6 Mio | 288,9 Mio | +27,3 Mio |
| Affichage de la navigation au démarrage | 625 ms | 643 ms | +18 ms |
| Affichage du titre de Maîtrise à la première ouverture | 190 ms | 184 ms | −6 ms |

L’installateur est local sous `D:/Temp/wfhelper-perf-build/candidate-setup.exe`. Le binaire avant installation ouvre les vues dans WebView2. L’essai local de détachement a ouvert Cycles, mais l’état épinglé n’a pas été confirmé par le banc. L’installation, sa mise à niveau et Linux restent à vérifier. Le frontend embarqué passe de 1,16 à 2,57 Mio de fichiers non compressés et le catalogue ajoute les descriptions et les composants de Maîtrise. Le coût WebView2 supplémentaire reste à isoler avant de clôturer.

Le banc natif a isolé le navigateur, mais Windows a conservé le répertoire de données Tauri du compte. Le lancement sur un instantané de recette daté du jour a enregistré une observation dans le journal statistique local. Le détachement a aussi rafraîchi le fichier de géométrie de Cycles. Les relevés de performance suivants ont utilisé un fichier antidaté, qui s’affiche sans enregistrer une observation du jour. Pour les essais qui écrivent des préférences ou des observations, utiliser la recette empaquetée dans un compte jetable.


## Notifications et coût de démarrage

- La cloche affiche les rappels Monde et Arbitrages conservés dans le journal local. Compteur depuis la dernière ouverture, ordre antéchronologique, suppression individuelle, effacement et fermeture au clavier. Comparaison avec le scénario Electron sur deux entrées et recette Chromium avec notification simulée. Reste à vérifier la livraison native jusqu’au journal dans les paquets et à traiter les autres producteurs de la référence.
- Le premier rendu charge 199 ko de JavaScript décodé sur trois essais alternés dans Edge headless, contre 670 ko avant le découpage. Après ouverture de Maîtrise puis d’Inventaire, il charge 554 ko contre 670 ko. Le tas V8 est une mesure distincte de la mémoire privée agrégée WebView2.
- Les recettes Windows et Linux doivent vérifier les entrées visibles des nouveaux écrans. La recette Linux sélectionne le filtre Manquants et attend les cartes « Non possédé », y compris après redémarrage. Le scénario Chromium confirme la persistance du filtre sur une collection synthétique.


Le premier candidat partagé `a12e3dd8` a été compilé localement en NSIS non signé (8,99 Mio). Nouveau relevé sur Windows après le découpage des modules, toujours trois démarrages alternés, même stock synthétique et nouveau profil WebView2.

| Mesure | Base Git `ee1925f3` | `a12e3dd8` |
| --- | ---: | ---: |
| Mémoire privée du processus Rust avec le stock ouvert | 22,0 Mio | 23,0 Mio |
| Mémoire privée de l’arbre avec le stock ouvert | 257,2 Mio | 296,5 Mio |
| Affichage de la navigation | 689 ms | 702 ms |
| Affichage du titre de Maîtrise au premier clic | 208 ms | 225 ms |

La réduction du JavaScript au démarrage ne s’est pas traduite par une réduction de la mémoire privée de l’arbre dans ce scénario. Les deux relevés natifs sont conservés dans `D:/Temp/wfhelper-perf-build/`. Le diagnostic doit comparer des branches avec les mêmes images à l’écran et distinguer l’allocation du moteur de rendu des allocations des autres processus WebView2.
## Candidat 0.1.3

L’utilisateur a autorisé une préversion regroupant les changements depuis 0.1.1 dès qu’un seuil acceptable est atteint. Le seuil retenu est la réussite sur le même commit des recettes Windows NSIS, Debian et AppImage, dont Monde, Syndicats et Maîtrise. Le tag et les paquets portent la version 0.1.3. Le brouillon 0.1.2 contient d’autres paquets. La préversion et la parité complète restent deux jalons distincts.

- Inventaire → Ressources a été comparé sur les mêmes deux stocks (42 Neurodes et 1 234 Vestiges du Néant), à 1 145 et 650 px utiles. Les cartes suivent le tri alphabétique, la densité de la référence et l’affichage exact du stock. Le test ouvre le détail au clavier. Les langues et la source des images du banc Rust diffèrent, et le filtre Stock minimum reste visible dans la barre Rust. Paires dans `D:/Temp/wfhelper-inventory-view-pair`.
- Les liens Retours, Discord et Patreon sont visibles dans les rails normal et compact. Retours ouvre les Issues du fork, alors que la référence permet d’envoyer un retour depuis son dialogue. La recette vérifie les clics simulés, le clavier et le défilement indépendant du rail.
- La Collection Maîtrise limite sa zone de défilement à la hauteur utile. La dernière carte et le retour du focus ont été vérifiés à trois tailles dans Edge. Sur le même binaire Windows `577820aa`, trois démarrages alternés, même stock synthétique antidaté et rendu de la grille avant retour à Inventaire, la médiane de l’arbre WebView2 passe de 320,6 Mio avec le défilement du document à 315,3 Mio avec la zone bornée. Le processus Rust reste à 22,4 Mio. Ce gain isolé de 5,3 Mio ne résorbe pas l’écart global avec `ee1925f3`.
- Sous Linux `f1cc3e79`, la recette du paquet Debian confirme qu’un rappel du Monde arrive au service de notifications, apparaît dans la cloche et peut être effacé. Sous Windows `943e4ecf`, le NSIS 0.1.3 a remplacé les versions publiques 0.1.0 et 0.1.1, et la recette a vérifié la cotation locale de Rhino Prime aux deux démarrages. La série complète reste à vérifier sur le nouveau candidat.

## Vérifications locales après 0.1.3

Les trois changements ci-dessous sont sur le candidat visuel local. Le navigateur a utilisé des données synthétiques. La vérification native sur un même paquet, puis le passage à Linux, restent ouverts.

| Parcours | Contrôles effectués | Différences et vérifications ouvertes |
| --- | --- | --- |
| Monde → Quotidien / Hebdo | Même horloge, même recherche Netra et largeurs utiles de 1 200 et 650 px. Deux colonnes puis une, hauteur repliée de 39 px des deux côtés et ligne de 31,03 px dans Rust contre 30,73 px dans Electron. Entrée replie, Espace rouvre, effacer la recherche conserve l’état. Le compteur passe de 0/5 à 1/5 puis à 0/5. | Langue anglaise dans Electron et française dans Rust. Le contour de focus et l’alignement de la grille dans la page diffèrent encore. |
| Syndicats → Sacrifice → Arbre | Fiche et arbre séparés, même largeur de dialogue à 1 440 et 760 px de fenêtre, deux fermetures successives par Échap et retour au bouton source. Même recette de Forma, 35 000 crédits, 23 h et cinq ingrédients à 0/1. Pour deux objectifs, stock de 1 Forma sur 2. | Electron dispose des nœuds graphiques et classe le schéma Forma avec les ressources. Rust affiche une liste et sépare le schéma. L’absence de cotation a été simulée et l’étiquette Marché diffère. Répéter avec le build empaqueté. |
| Maîtrise → Codex | Barre de filtres et action d’actualisation, Sources repliées par défaut, grille, fiche de l’ennemi et retour du focus au clavier. Vérification du débordement à 1 440, 760 et 460 px de fenêtre. | Les captures des deux clients n’utilisent pas la même liste d’ennemis. Rejouer le profil en ligne et la copie locale dans le paquet. |

Captures synthétiques sur D: sous les préfixes « wfhelper-tracker-pair-refined- », « wfhelper-syndicates-pair-ZU9KBW », « wfhelper-codex-reference-843a » et « wfhelper-codex-rust- ».

Les [recettes Windows NSIS](https://github.com/kepos-labs/wfhelper-rust/actions/runs/47992435069) et [Linux DEB/AppImage](https://github.com/kepos-labs/wfhelper-rust/actions/runs/47992435071) ont réussi sur le même commit `385bf6fd`. Windows a notamment vérifié le retour depuis l’arbre de sacrifice, le repli du groupe Netra après une recherche et l’association d’un relevé Codex. Ces scénarios installés complètent les comparaisons visuelles synthétiques.

Sur le lot visuel suivant, les paires « world-overview-pair- » comparent le résumé, les cycles et le Circuit à 1 200 et 650 px utiles, avec une horloge et des données communes. Les cinq badges de cycles reprennent les couleurs de la référence et les récompenses du Circuit restent dans leurs sections. Le résumé et le suivi affichent le coût de Teshin. Un coût de zéro reste visible, un coût absent laisse le nom seul et une offre expirée laisse la tâche inactive. Les contrôles de rappel des cycles et la recette de ce rendu dans les paquets restent ouverts.

Sur Syndicats, l’arbre de fabrication affiche des cartes reliées et réserve un pied visible au récapitulatif. Les paires synthétiques Forma sous `D:/Temp/wfhelper-syndicates-pair-wpgDm1` couvrent Electron et le rendu Rust à 1 440 et 760 px de fenêtre. Rust dispose le coût et les manques côte à côte, puis passe les manques au-dessus sur 480 px. Une liste de 17 ingrédients reste accessible au clavier. Une deuxième recette ouvre le Gallium de Keratinos, constate le passage de 1 à 4 exemplaires sans fermer l’arbre et vérifie le retour du focus. La recette Windows installée couvre aussi la présence du récapitulatif sous le canevas. Le classement du schéma Forma et certains contrôles de l’arbre restent différents.

Le parcours Keratinos a aussi été rejoué avec le backend Rust dans le vrai WebView2, sur un profil et un catalogue synthétiques. À 1 180 × 790 px, le récapitulatif reste visible sous le canevas, la fiche du Gallium passe de 1 à 4 exemplaires pendant qu’elle est ouverte et Échap restitue le focus au sacrifice. Le journal de preuve reste dans `D:/Temp/wfhelper-native-syndicate-tree.log`.

| Parcours | Comparaison locale Electron `06fa6897` / Rust | Encore ouvert |
| --- | --- | --- |
| Monde → Cycles planétaires | Mêmes cycles à 1 200 et 650 px utiles. Cinq cloches. Activation Cetus au clavier et maintien de l’état après repli et rechargement. Le délai des cycles accepte 0 et 120, refuse 121 et laisse Baro et fissures à 30 dans le scénario. Un profil existant conserve son délai antérieur pour les cycles. Preuves `D:/Temp/world-cycle-bells-*`. | La réception d’une notification de changement de phase à 0 minute reste à confirmer dans le paquet. Le bouton de détachement et la langue diffèrent. |
| Maîtrise → Objectifs → Besoins communs | Même stock et mêmes deux recettes. Panneau apparié à 1 082,50 et environ 537 px utiles. Trois puis une colonne, lignes de 31,06 px, taux et ordre identiques. Entrée et Espace conservent le focus, les Sources du Gallium ouvrent le Wiki et un coût partiel reste sans pourcentage. Captures synthétiques dans `D:/Temp/wfhelper-planner-pair-gpr85E`. | La paire utilise un backend simulé côté Rust. Les libellés, l’anneau de focus et la position globale de l’encadré diffèrent. Les autres cartes d’objectifs et la feuille de route restent à comparer. |

## Vérification de la préversion 0.1.5

Le tag `rust-v0.1.5` pointe sur `e33ba70f`. Les recettes [Windows NSIS](https://github.com/kepos-labs/wfhelper-rust/actions/runs/47997922702), [Linux DEB/AppImage](https://github.com/kepos-labs/wfhelper-rust/actions/runs/47997922693) et [CI](https://github.com/kepos-labs/wfhelper-rust/actions/runs/47997922712) ont réussi sur ce SHA. Le paquet Windows couvre le déclenchement de lecture de l’inventaire, la couverture de 12 % pour le Gallium de Keratinos, le récapitulatif du sacrifice et le changement de phase de Cetus avec un délai de 0 minute. Linux couvre le démarrage des deux formats, les scénarios installés Monde, Syndicats et Maîtrise, et la conservation du profil à la mise à niveau. Les overlays restent à exercer dans Warframe.

Comparaison Windows de l’exécutable extrait du NSIS publié et de l’exécutable extrait du NSIS local `ee1925f3`. Trois démarrages alternés, même instantané synthétique antidaté, répertoires WebView2 et AppData isolés. Le relevé initial est pris sur la vue de démarrage avant de naviguer vers Maîtrise et Inventaire. Il utilise un instantané configuré, donc il ne mesure pas un démarrage sans source d’inventaire.

| Médiane | Base `ee1925f3` | `0.1.5` | Écart |
| --- | ---: | ---: | ---: |
| Installateur NSIS | 7,55 Mio | 6,89 Mio | −0,66 Mio |
| Mémoire privée de l’arbre au démarrage | 224,4 Mio | 254,2 Mio | +29,8 Mio |
| Mémoire privée du processus Rust avec Inventaire ouvert | 18,8 Mio | 19,4 Mio | +0,6 Mio |
| Mémoire privée de l’arbre avec Inventaire ouvert | 255,4 Mio | 301,0 Mio | +45,6 Mio |
| Affichage de la navigation | 1 588 ms | 2 080 ms | +492 ms |
| Affichage du titre de Maîtrise au premier clic | 39,3 ms | 46,5 ms | +7,2 ms |

L’arbre de chaque essai compte sept processus. À l’ouverture, les mesures varient de 623 à 1 812 ms pour la base et de 668 à 2 181 ms pour la préversion. Le temps de départ demande donc une série plus longue. Les installateurs proviennent de chaînes différentes, ce qui empêche d’attribuer l’écart de taille au seul code. L’écart de mémoire de l’arbre est à diagnostiquer. Le journal et les mesures brutes restent sous `D:/Temp/wfhelper-perf-015-ab.log` et `D:/Temp/wfhelper-perf-015-ab/perf-summary-015-ab.json`.

## Comparaisons après la préversion

Une seconde série Windows de cinq démarrages alternés a mesuré la mémoire privée par rôle. Même paire de binaires, même instantané synthétique et nouveau profil WebView2 à chaque démarrage.

| État | Arbre base → 0.1.5 | Processus GPU WebView2 base → 0.1.5 | Tas JavaScript base → 0.1.5 |
| --- | ---: | ---: | ---: |
| Tableau de bord avant navigation | 224,5 → 255,3 Mio | 113,4 → 137,8 Mio | 4,0 → 3,9 Mio |
| Maîtrise ouverte | 250,6 → 289,0 Mio | 121,9 → 155,5 Mio | 5,4 → 6,4 Mio |
| Inventaire après Maîtrise | 264,9 → 301,6 Mio | 133,6 → 161,8 Mio | 5,9 → 7,3 Mio |

Le processus GPU explique la plus grande part de l’écart dès le tableau de bord. Les valeurs sont des octets privés du processus Windows. Elles ne mesurent ni la VRAM ni la mémoire GPU partagée. Les deux séries de démarrages donnent des médianes de sens inverse. Aucune conclusion de vitesse ne découle de cet échantillon. Les données brutes par rôle sont dans `D:/Temp/wfhelper-perf-015-ab/perf-summary-015-roles.json`.

Sur trois paires d’essais supplémentaires avec le même binaire 0.1.5, bloquer les requêtes d’images depuis le navigateur ramène la médiane de 303,3 à 298,1 Mio après Inventaire. Le processus GPU passe de 163,8 à 161,3 Mio. Le banc installe l’interception après la connexion à WebView2 et recharge la page. Ce contrôle laisse les allocations initiales du processus en place. Les données brutes sont dans `D:/Temp/wfhelper-perf-015-ab/perf-summary-015-assets.json`.

La comparaison avec le NSIS Windows publié en 0.1.4, construit par les mêmes recettes GitHub, situe cet écart avant 0.1.5. Après Inventaire, sur trois démarrages alternés, l’arbre passe de 299,9 à 303,7 Mio et le processus GPU de 163,2 à 163,8 Mio. Avant navigation, l’arbre passe de 254,9 à 253,5 Mio. Les empreintes des deux installateurs ont été vérifiées. Données brutes dans `D:/Temp/wfhelper-perf-015-ab/perf-summary-014-015-ci.json`.

- **Monde → Arbitrages.** Graphify a relié `ArbiSchedule.svelte` à `filterScheduleEntries()` et à son test. Les sources Electron sont identiques entre l’index du fork `3ab39eee` et `06fa6897`. Les deux clients affichent les mêmes trois créneaux à 1 200 et 650 px utiles, isolent Hepit au clavier, retrouvent les trois créneaux après effacement et savent cocher tous les nœuds. Rust conserve les anciens préréglages explicitement vides. Preuves `D:/Temp/wfhelper-arbi-nodes-after-*`. Le tableau et le panneau de rappels restent visuellement différents. Le scénario Rust utilise un backend simulé.
- **Monde → Baro → Ajouter aux favoris.** À 1 200 et 650 px utiles, les deux clients conservent la visite actuelle, la recherche des offres et celle du catalogue après un ajout. Entrée permet d’enchaîner le second ajout grâce au déplacement du focus. Les deux objets figurent dans les favoris, chacun à quantité 1. Graphify a retrouvé `BaroPlanner.svelte`, son calcul et son magasin de favoris, confirmés au SHA de référence. Captures et journal dans `D:/Temp/wfhelper-baro-add-after-*`. La comparaison Rust utilise un catalogue synthétique et l’IPC simulé. La présentation de l’historique, la densité et les libellés restent à rapprocher.
- **Syndicats → Arbre.** Les composants Electron `CraftingTree.svelte`, `CraftingTreeNode.svelte` et leur calcul `craftingTree.ts`, repérés par Graphify, correspondent à la référence figée. Le canevas Rust gagne 61 px de hauteur à 1 440 et 760 px de fenêtre. La barre compacte, les interrupteurs au clavier, le glisser-déplacer, le zoom et la mise à jour du Gallium passent dans le banc Edge. Preuves `D:/Temp/wfhelper-syndicates-pair-TYYlZ4` et référence `D:/Temp/wfhelper-syndicates-pair-wpgDm1`. Le déplacement est borné au défilement dans Rust et le paquet reste à tester sur ce changement.
- **Syndicats → Réputation.** Graphify a relié la vue Electron à `src/lib/syndicates/rankup.ts`, vérifié sur la référence figée. La ligne de réputation garde sa géométrie lorsqu’un instantané ne renseigne pas ce syndicat. Rust affiche « Réputation inconnue » et une piste décorative. Le zéro observé de Cephalon Suda garde sa jauge numérique, le rang maximal de Red Veil reste à 100 % et une réserve épuisée reste distincte d’une réserve inconnue. Preuves Rust à 1 440 et 760 px de fenêtre dans `D:/Temp/wfhelper-syndicates-pair-1J73KQ`. Le repli à zéro d’Electron pour une donnée absente a été vérifié dans sa source. Le cas incomplet reste à vérifier dans un paquet Rust installé.
- **Maîtrise → Feuille de route.** Graphify a relié la vue Electron à `MasteryRoadmap.svelte`, puis aux contrôles partagés. La barre de Rust garde la recherche et la catégorie d’un mode à l’autre, réinitialise le tri à la bascule et remet les données déjà chargées à disposition. Avec le même jeu synthétique, les barres mesurent 48 px de haut à 1 082,50 px utiles et 87 px à environ 593 px. La recette vérifie le tri des prix, la fiche de Kappa suivie par identifiant, le retour du focus, la restauration du mode et l’absence de débordement à 460 px. Paires dans `D:/Temp/wfhelper-roadmap-pair-rYbgDj`. Les cartes, les libellés, les catégories approvisionnées progressivement et le backend dans le paquet restent à comparer.
- **Maîtrise → Feuille de route → Cartes.** Quatre états comparés avec le même catalogue et les mêmes cotations à 537,50 et environ 506,5 px utiles. Les cartes possédé, schéma et relique mesurent 80,75 px. La carte Platine mesure 84,80 px. Les vignettes mesurent 60 × 60 px. Le clic sur l’image ouvre le bon identifiant, un nouveau devis actualise le prix dans la fiche et sur la carte, l’épinglage apparaît dans Objectifs et Échap restitue le focus. Les pièces à obtenir et le détail des prix restent accessibles dans la fiche. Paires dans `D:/Temp/wfhelper-roadmap-cards-sDXzpY`. Le rendu des sections extérieures, les libellés et la recette du paquet restent ouverts.
- **Monde → Baro → Historique.** Graphify a relié le statut de la boutique Electron à `BaroLastSeen.svelte` et le calcul des offres Rust à `baroVisits.js`. À 1 200 et 650 px utiles, la visite du 24 novembre donne 10 ducats et indique que l’offre est aussi disponible lors de la visite actuelle. Une offre d’archive indique le 1er décembre comme dernière apparition, 0 ducat et un prix en crédits inconnu. Les visites sélectionnées changent les tarifs affichés, tandis que le budget reste à 60 ducats. Captures dans `D:/Temp/wfhelper-baro-history-after-*`. La densité, les libellés et le paquet installé restent à vérifier.
- **Syndicats → Sacrifice → Marché.** Graphify a relié la fiche Electron au résolveur d’identifiants et au chargeur de prix. Pour Forma, la comparaison à 1 440 et 760 px de fenêtre montre un statut sans bouton de cotation dans les deux clients. Rust indique l’absence de correspondance exacte dans le catalogue. Une erreur de transport conserve le bouton de relance et un résultat exact rétablit le prix 48 h et le lien. Le focus rejoint le statut si la relance supprime le bouton. Paires synthétiques dans `D:/Temp/wfhelper-syndicates-pair-wpgDm1` et `D:/Temp/wfhelper-syndicates-pair-7QJIe4`. Le paquet installé reste à vérifier.
- **Maîtrise → Incarnon.** Graphify a retrouvé le suivi Incarnon et le catalogue Electron. Sur 47 entrées synthétiques, les deux clients indiquent 2/47 déverrouillés. Les cartes distinguent une évolution de 4/5, un adaptateur en réserve et une arme de base manquante. À environ 1 083 et 512 px utiles, les cartes comparées ont les mêmes hauteurs. La recette vérifie le choix de Braton Prime par identifiant, le retour du focus après Échap et la persistance du filtre Adaptateur disponible. Comparaison dans `D:/Temp/wfhelper-incarnon-pair-yVFE21`. Les libellés, le contour de focus et le panneau de rotation diffèrent encore. L’IPC de la comparaison est simulé.
- **Recette native Maîtrise → Prix des pièces.** La recette Windows de `4456507c` cliquait sur Platine pendant le chargement du modèle et restait dans Actions accessibles. Le sélecteur attend désormais que Platine soit activable et confirme la vue avant de chercher Rhino Prime. Après cette correction, le binaire Windows local et le cache synthétique reproduisent deux fois le prix exact de 17,5 platines pour les Neuroptiques, même au redémarrage hors ligne. La recette DEB/AppImage utilise le rôle d’accessibilité que WebKitGTK expose pour un bouton ouvrant un dialogue. La validation des paquets se fera sur le candidat intégrant ces corrections.

## Collecte d’inventaire

| Parcours | Electron `06fa6897` | Rust/Tauri |
| --- | --- | --- |
| Préparation sur Windows | L’assistant installe le helper. | Depuis 0.1.4, l’assistant télécharge l’exécutable 1.1.2 et contrôle son empreinte. La recette Windows de cette préversion l’a confirmé. |
| Production pendant une session | Electron déclenche la collecte après connexion au jeu, puis l’espace de dix minutes après un succès. | Chaque lancement manuel du helper produit un seul export. La production autonome pendant une session reste un écart. |
| Consommation des instantanés sur Windows | Le mode automatique découvre les instantanés et surveille le fichier découvert. | Le candidat choisit le plus récent des deux exports du helper, dans son propre dossier ou dans celui d’Electron. Il conserve le dernier stock valide si une réécriture échoue, y compris si l’utilisateur reconnecte le suivi pendant l’erreur. |
| Sources manuelles et Linux | Linux dispose aussi d’un collecteur dans l’application. Les sources manuelles entraînent leur propre lecture. | Windows et Linux savent importer un JSON ou le cache AlecaFrame, ou démarrer sans inventaire. La production intégrée sous Linux reste un écart. |

La [recette Windows de `385bf6fd`](https://github.com/kepos-labs/wfhelper-rust/actions/runs/47992435069) a validé deux exports du dossier Rust, un export Electron plus récent, une réécriture tronquée, la reconnexion du suivi et un export réparé. La recette suivante sélectionne aussi un JSON manuel, vérifie la priorité de ce choix quand le helper écrit et contrôle sa persistance au redémarrage. Les fichiers sont synthétiques. La collecte réelle et sa cadence se vérifient séparément en jeu.

Les statistiques repartent du solde observé dans le nouveau fichier lorsque le chemin change. Un test du journal montre que deux gains réels de 2 et 3 crédits font 5, même si les soldes de départ des deux sources diffèrent de 90. Le Codex résout l’association depuis le dernier relevé accepté, avec vérification de son empreinte. Un export incomplet dans un autre dossier laisse donc valides les scans du relevé conservé.

### Déclencheurs de la référence Electron

| Événement | Effet observé dans le code de référence |
| --- | --- |
| Ouverture de WFHelper, retour à la source helper, activation de la synchronisation, téléchargement réussi | Réévalue le suivi en arrière-plan. Si le suivi est activé pour la source helper, un premier passage est possible immédiatement lorsque l’export a au moins dix minutes ou manque. Un export récent repousse le passage jusqu’à la fin du délai. |
| Jeu ouvert après un premier passage interrompu | Le passage suivant peut collecter. Si le jeu est identifié comme fermé, le passage ne lance rien. Electron réessaie au bout de 90 secondes après un jeu fermé, un accès refusé ou une session encore hors connexion. |
| Connexion à Warframe reçue dans le journal | Peut avancer une tentative manquée ou l’attente du premier succès. Une collecte déjà réussie garde son délai. |
| Bouton **Run helper now** dans l’assistant en attente du premier relevé | Déclenche une collecte sur demande, même si le suivi automatique est coupé. Le mode sans inventaire bloque cet appel. |
| Fin de mission avec le suivi des missions activé | Le module de récompenses essaie de récupérer un relevé pour calculer les gains, après trois secondes et avec une seconde tentative si le relevé reste trop ancien. Il alimente l’historique des missions sans réécrire l’inventaire général. Une mise à jour normale peut aussi aider à attribuer les gains en attente. |
| **Load Helper Data**, ouverture d’un JSON, import AlecaFrame, modification du fichier surveillé | Le lecteur charge les données existantes. Sélectionner la source helper peut, en parallèle, remettre la synchronisation en marche. |

Le candidat Rust relit la source locale au démarrage et en arrière-plan toutes les douze secondes. Le retour dans la fenêtre et l’installation réussie du helper peuvent accélérer la lecture. En mode helper, une connexion réussie dans `EE.log` déclenche une vérification immédiate. La fin de mission en déclenche une après trois secondes. Ces signaux sont indépendants des overlays. Windows et les installations Steam Proton détectées utilisent leur journal habituel. Le chemin absolu `WFHELPER_EE_LOG` couvre les installations personnalisées. Un JSON ou le cache AlecaFrame sélectionné reste prioritaire et le mode sans inventaire ignore les fichiers. Ces déclencheurs relisent les exports présents. La production autonome d’un export frais pendant la partie reste un écart.

Références au SHA Electron figé : [pilotage par source](https://github.com/WFHelper/WFHelper/blob/06fa689715b0488eb6345b3b1649425cd5a268c8/services/inventorySync.ts#L50-L72), [cadence et reprises](https://github.com/WFHelper/WFHelper/blob/06fa689715b0488eb6345b3b1649425cd5a268c8/services/apiHelperRunner.ts#L538-L650), [appels de l’assistant](https://github.com/WFHelper/WFHelper/blob/06fa689715b0488eb6345b3b1649425cd5a268c8/main.ts#L575-L592) et [suivi des récompenses](https://github.com/WFHelper/WFHelper/blob/06fa689715b0488eb6345b3b1649425cd5a268c8/services/missionRewards.ts#L253-L281). Tests Electron ciblés, 111 réussis avec horloge et collecteurs simulés. Aucune collecte en jeu pendant cette vérification.
