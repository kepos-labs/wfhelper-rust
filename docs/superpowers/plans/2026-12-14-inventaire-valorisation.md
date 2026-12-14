# WFHelper Rust · Plan de développement 0.1.7 à 0.1.9

**Jalon actif · 0.1.7 — Inventaire, valorisation et confort d’utilisation**

Le joueur doit pouvoir savoir de quand date son stock, retrouver ses réglages et comprendre la valeur affichée pour chaque objet. Le résultat attendu est un candidat unique, vérifié sous Windows et Linux. Les versions 0.1.8 et 0.1.9 ont leurs propres critères de sortie. Elles ne conditionnent pas la 0.1.7.

## Point de départ et organisation

- Base Rust `c944be72044471ad60a943525b0714f9db308f15` sur `rust/mastery-visual`. Référence Electron 2.1.1 `06fa689715b0488eb6345b3b1649425cd5a268c8`. Relever la révision et les modifications locales à chaque reprise.
- Déjà présents sur la base de départ, les cartes et listes, les ducats du catalogue signé, les cotations des mods par rang dans Inventaire et les nouvelles vues Réglages et Statistiques. Conserver ces acquis et les retester sur le candidat.
- Ce plan fixe le périmètre des trois préversions. Conserver les [règles de coordination et les contrôles historiques](2026-12-12-coordination-parite.md), la [méthode de parité](../../parite-visuelle.md) et les [scénarios par vue](2026-12-08-parite-visuelle-toutes-les-vues.md). Comparer la révision du graphe Graphify aux sources avant réutilisation.
- Commencer par le lot 1. Les travaux indépendants peuvent avancer en parallèle. Valider les données avant de brancher les vues qui les consomment. Une seule personne intègre et produit le candidat.
- Cocher chaque ligne après vérification observable. Consigner le SHA, le scénario, le résultat et les écarts dans le registre en fin de document. Séparer lecture de code, tests synthétiques, exécution native et paquets installés.

| Responsable | Premier travail | Suite et limites de propriété |
| --- | --- | --- |
| Coordination | État global et diagnostic dans `App.svelte` et `Settings.svelte` | Raccordements entre vues, mesures, documentation et recettes. Relire les contrats avant intégration. |
| Agent Préférences | Fonderie, Analyse de partie, Rivens et Statistiques | Restaurer les préférences et tester les liens directs. Puis vérifier les régressions sur profil isolé. |
| Agent Inventaire | Tris, filtres et seuils de `Inventory.svelte` | Favoris, ressources, fiches et intégration des données dans les cartes et listes. |
| Agent Valorisation | Vérifier les rangs disponibles et le stock transmis au tableau de bord | Adaptateurs Rust, calculs de prix, tests métier et widget. Transmettre les champs et unités à l’agent Inventaire. |

Attribuer les fichiers partagés à un seul responsable par étape. Si deux tâches nécessitent le même fichier, les séquencer. Ne pas lancer plusieurs fenêtres sur le profil du joueur. Conserver les données personnelles, journaux et captures hors Git.

## 0.1.7 · Lot 1 — Corrections rapides

| Suivi | Travail | Validation attendue |
| --- | --- | --- |
| [x] 1.1 | Afficher la fraîcheur globale dans la barre d’état à partir de `inventory_source.last_import` en secondes. Reprendre le seuil Electron de `Titlebar.svelte`. | À 60 minutes le relevé reste récent, au-delà il est ancien. Afficher l’âge en jours après 24 h. Une date absente ou future, une source désactivée, une erreur de lecture et un dernier stock conservé restent distincts. Un rafraîchissement des prix ne change jamais cet âge. |
| [x] 1.2 | Au clic, ouvrir Réglages → Général → Inventaire. Distinguer source réellement lue, date du dernier relevé valide, état du fichier et présence de la version vérifiée du helper dans le dossier Rust sous Windows. | Tester un ancien fichier Electron avec helper Rust installé sans nouveau fichier, puis un nouveau relevé valide et un fichier tronqué. Expliquer le suivi du fichier. Ne jamais annoncer une collecte réussie sur la seule présence de l’exécutable. Masquer les contrôles Windows sur Linux. |
| [x] 1.3 | Conserver le tri, la direction, les filtres compatibles et le seuil de valorisation par groupe d’inventaire. | Passer de Mods à Pièces puis relancer. Retrouver les deux configurations. Réinitialiser une seule catégorie sans affecter l’autre. Préserver les préférences existantes et ignorer une valeur invalide. |
| [x] 1.4 | Rouvrir le dernier sous-onglet de Fonderie et restaurer ses filtres. | Un raccourci explicite du tableau de bord ouvre la vue demandée même si une autre était mémorisée. |
| [x] 1.5 | Conserver Arbitrages ou Profit-Taker et les périodes compatibles dans Analyse de partie. | Revenir après relance. La vue Missions ne doit ni écraser ni récupérer ces préférences. |
| [x] 1.6 | Compléter les préférences des Rivens par le tri et les filtres propres à chaque vue. | Préserver le format compact ou complet et le dernier onglet. Aucun filtre invisible ne doit vider les résultats des Voilés. |
| [x] 1.7 | Restaurer la période, les séries et la vue personnelle des Statistiques. | Garder les préférences distinctes de celles de l’Analyse des échanges. Vérifier la période glissante après changement de jour et une préférence devenue invalide. |

Utiliser les mécanismes de stockage existants. Éviter de conserver les recherches libres, noms de joueurs ou données de session. Tester avec le stockage indisponible. Le diagnostic reste local, sans changement silencieux de source.

## 0.1.7 · Lot 2 — Finalisation de l’Inventaire

| Suivi | Travail | Validation attendue |
| --- | --- | --- |
| [x] 2.1 | Partager les favoris et leur filtre avec Marché via `marketFavorites.js`. | Un favori créé ou retiré d’un côté se reflète de l’autre après navigation et relance. Distinguer rang 0, rang maximal et variante. Conserver les alertes existantes. |
| [x] 2.2 | Étendre les piles et cotations par rang aux Arcanes après vérification de leur représentation dans les données. | Vérifier le total physique avant et après filtrage, y compris les rangs inconnus. Ne pas ajouter les exemplaires consommés pour améliorer un Arcane. Aucun transfert de prix entre rangs. |
| [x] 2.3 | Valoriser les ensembles complets par leur référence commerciale exacte. Montrer séparément la somme des pièces. | Une recette demandant deux exemplaires du même composant produit le bon nombre d’ensembles. Le patrimoine ne compte pas à la fois un ensemble virtuel et ses composants. Conserver les réservations. |
| [x] 2.4 | Réutiliser les données d’éclats de Maîtrise pour les cartes et fiches des Warframes. | Deux exemplaires d’une Warframe peuvent porter des éclats différents. Conserver couleur, variante Tauforgé et emplacement si disponibles. Distinguer stock libre et installé. |
| [x] 2.5 | Raccorder Ressources au Wiki et aux sources de butin déjà connues. | Vérifier deux objets homonymes, une source inconnue et le retour à la recherche et à la page d’origine. |
| [x] 2.6 | Harmoniser les fiches et actions d’objet sur les dix catégories, en réutilisant les éléments communs et en chargeant le détail à la demande. | Comparer Tout, Pièces, Reliques, Mods, Arcanes, Ensembles, Équipement, Compagnons, Ressources et Divers. En cartes et en liste si disponibles, vérifier identité, illustration, quantité, badges, prix, liens et retour du focus. |

## 0.1.7 · Lot 3 — Cohérence des prix

Le travail sur le tableau de bord peut commencer en parallèle du lot 1. Les tests de cohérence finaux attendent 2.2 et 2.3. Utiliser le relevé groupé du VPS et le catalogue signé existants, sans nouvelle requête par carte.

| Suivi | Travail | Validation attendue |
| --- | --- | --- |
| [x] 3.1 | Raccorder `DashboardInventoryValue.svelte` aux piles par rang et au calcul de `inventoryValue.js` sur une même révision de stock. | Sur un jeu fictif de trois R0 à 3 PL, un R5 à 6 PL et un R1 inconnu, les deux vues indiquent au moins 15 PL et un rang sans prix à périmètre identique. |
| [x] 3.2 | Harmoniser Inventaire et Reliques pour un même objet, rang, source et instant. | Comparer les prix unitaires et les ducats sur les mêmes identifiants. Vérifier séparément la valeur attendue d’une relique pondérée par les chances et la taille de l’escouade. |
| [x] 3.3 | Afficher la date d’observation de la cotation quand elle est connue. | Une réponse HTTP 304, un redémarrage ou une lecture du cache ne rajeunit ni les prix ni l’inventaire. Distinguer ventes conclues et offres en direct. |
| [x] 3.4 | Partager les règles d’expiration et d’absence de données. | Un prix manquant ou expiré ne devient jamais zéro. Un zéro confirmé reste identifiable. Un total incomplet est signalé, le ratio sans prix reste inconnu et les ducats valides restent visibles. |
| [x] 3.5 | Vérifier le redémarrage hors connexion et la reprise en ligne. | Tester cache antérieur, cache valide, expiré, corrompu et absent. Garder les valeurs encore valides, puis actualiser sans duplication ni perte des préférences. |

## 0.1.7 · Lot 4 — Validation du candidat unique

- [ ] **4.1 Comparaison visuelle.** Rejouer les parcours touchés dans Electron et Tauri avec la même langue, le même thème et les mêmes données fictives. Vérifier survol, clavier, défilement, détails, retour et relance.
- [x] **4.2 Tailles.** Vérifier au minimum 860, 1 136 et 1 700 px de largeur avec barre latérale dépliée et réduite. Consigner les débordements, textes rognés et actions inaccessibles.
- [x] **4.3 Inventaire.** Tester installation vierge, inventaire valide vide, ancien, désactivé, absent, invalide puis rétabli. Simuler un changement de fichier pendant une lecture. Rejouer les régressions des lots A et B du plan du 12 décembre.
- [x] **4.4 Données publiques.** Utiliser le vrai catalogue signé et le VPS avec un profil synthétique. Vérifier téléchargement initial, réutilisation conditionnelle, expiration, panne et retour en ligne. Contrôler les ducats sur les pièces Prime de la génération réellement testée.
- [ ] **4.5 Performances.** Comparer la base et le candidat optimisés sur le même poste, même stock et même cache. Mesurer sur trois ouvertures le délai jusqu’aux cartes utilisables, la mémoire privée de l’arbre de processus au repos puis après défilement et le poids installé. Documenter les écarts, notamment toute hausse durable.
- [ ] **4.6 Paquets.** Sur un seul SHA de test, vérifier [Windows NSIS](../../../.github/workflows/tauri-windows.yml) et [Linux DEB/AppImage](../../../.github/workflows/tauri-linux.yml). Inclure première installation, migration depuis 0.1.6, contrôle historique depuis 0.1.5, relance et mode hors ligne. Conserver les liens des exécutions. Après correction, relancer les deux recettes sur le nouveau SHA.
- [x] **4.7 Documentation.** Préparer README, CHANGELOG et notes 0.1.7 avec limites et migrations. Vérifier les numéros de version et les liens avant de figer le candidat. À la publication autorisée, vérifier le README de main.

Contrôles locaux depuis `tauri-desktop/`, puis vérification des parcours natifs sur le binaire réellement produit.

```powershell
node --test src/*.test.js
cargo test --locked --manifest-path ../rust-desktop/Cargo.toml --lib
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
cargo check --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
```

**Décision de sortie.** Préparer une seule branche de recette `rust/test-electron-reuse`. Une publication, un tag ou une promotion de main requièrent une instruction explicite. Avant clôture, chaque critère a une preuve ou un écart accepté. Les tests en jeu de collecte et d’OCR sont suivis séparément. Ne pas les déduire d’une simulation.

## 0.1.8 · Fabrication et progression

| Ordre | Travail | Critère de sortie |
| --- | --- | --- |
| 1 | Mutualiser les fiches et arbres de fabrication à partir des composants de 0.1.7. | Un même objet conserve identifiant, coûts et réservations entre les vues. Tester sous-recettes, surplus et branches cycliques. |
| 2 | Fonderie, Maîtrise et Syndicats. Aligner les catégories, la feuille de route, les objectifs et les sacrifices. | Deux projets concurrents et un sacrifice ne dépensent jamais deux fois les mêmes ressources. Comparer les manques avec le stock réel du scénario. |
| 3 | Wiki et planificateur de reliques. Relier composants manquants, sources, rotations, récompenses et raffinements. | Partir d’un objectif, trouver une source et revenir sans perdre les filtres. Conserver une probabilité vérifiable en solo et en escouade. |

## 0.1.9 · Marché, statistiques et analyse

| Ordre | Travail | Critère de sortie |
| --- | --- | --- |
| 1 | Alertes continues locales, offres d’achat et de vente par rang, accès aux Rivens depuis Marché. | Tester seuil franchi, anti-doublon, panne, reprise, rang et variante. Garder les offres instantanées distinctes des ventes conclues. |
| 2 | Statistiques personnelles et historisation des transactions. | Retrouver après relance un historique sans doublons, même après réimport, changement de jour ou interruption de collecte. |
| 3 | Analyse des échanges, périodes, catégories, partenaires et bénéfices FIFO. | Réconcilier totaux, frais et variations sur un historique synthétique. Signaler les coûts inconnus et vérifier l’export puis le réimport. |

Ces deux préversions reprennent chacune les contrôles du lot 4 sur leur propre candidat. Les opérations réelles sur un compte de marché restent hors de ce plan.

## Registre de suivi

| Révision | Critères | Preuve et résultat | Suite |
| --- | --- | --- | --- |
| `c944be72` | Point de départ | Sources et périmètre vérifiés le 14 décembre 2026. Aucune recette du candidat 0.1.7 revendiquée. | Commencer par 1.1 à 1.7 et préparer le scénario 3.1. |
| `05884dd2` et contrôle intégré | 1.1–1.2 | Profil Windows isolé, fichier Electron vieux de six jours, helper Rust 1.1.2 vérifié, nouveau JSON tronqué puis valide, désactivation et reprise. Le focus rejoint le diagnostic. Sous Edge, la scrutation de 30 secondes synchronise les deux vues sans événement. | Rejouer sur paquets. |
| `9b80bcdc` | 1.4–1.7 | Edge, 1 250 × 850, IPC simulés. Raccourci Fonderie prioritaire, périodes distinctes, journée glissante, Rivens voilés visibles avec préférences incompatibles, stockage corrompu et bloqué. | Contrôler la migration des profils. |
| `02fae813` et `33180425` | 1.3, 2.1–2.6, 3.1–3.4 | Edge, 1 136 × 850, dix catégories sur données synthétiques, retours Wiki et focus. Windows natif, deux Mag avec éclats distincts, Axi A1 exceptionnelle, favori Ash visible au Marché, ensemble et somme des pièces distincts. Quatre composants Ash ont les mêmes prix, dates et ducats dans les réponses Inventaire et Reliques. Tests de valorisation par rang, expiration et absence de double compte. | Comparer les fiches à Electron et contrôler la reprise hors ligne sur le candidat. |
| `d3217f25` | 4.6 | Ajout des empreintes des trois paquets publics 0.1.6 aux recettes. | Attendre les résultats des deux plateformes sur le même SHA. |

### Contrôles du candidat Windows du 14 décembre

Application `9d2fc9cd`, puis tests seuls `7413092b`. Exécutable Windows GNU optimisé de 52 298 543 octets, empreinte SHA-256 `3cc50d134880a0bbb8e741be85c539dc8a61cca81cf86069de9df41ac16db036`. Le premier passage Windows sur `f1306fd5` a détecté une recette de cache courant restée en v1. Le scénario de cache frais utilise maintenant la v3 et conserve son assertion réseau. La migration des formats v1 et v2 reste contrôlée séparément.

| Critères | Résultat et limites |
| --- | --- |
| 1.1–1.2 et 4.3 | Binaire natif, compte fictif, relevé Electron vieux de six jours, fichier Rust tronqué, stock vide valide, désactivation puis réactivation. Contrôle séparé de la synchronisation sans événement sous Edge. Premier démarrage sur paquet à vérifier. |
| 2.1–2.6 | Sous Edge avec IPC simulés, dix groupes, 19 retours de fiches et deux reliques inconnues, cartes et liste, retour Wiki et focus après retrait du dernier favori. En natif, favori Ash dans Marché, Axi A1 exceptionnelle avec récompenses, deux Mag, Arcane Égide R0 et R5, comparaison de l’ensemble Ash Prime et des pièces. |
| 3.1–3.5 | Prix et ducats identiques entre réponses Inventaire et Reliques pour quatre composants Ash. Sur cache chaud relu hors ligne, Tableau de bord et Inventaire affichent 78 PL et 340 ducats. Pour les caches expiré, corrompu et absent, les deux affichent « Inconnu » et 340 ducats. Tests séparés de reprise, d’expiration par rang et de réponse 304. |
| 4.1–4.2 | Grille comparée à 1 136 px aux captures Electron avec les mêmes douze schémas et quantités. Trois colonnes, cartes Rust de 249 × 217 px. Langues et données de prix différentes. Aucun débordement horizontal constaté pour cette grille à 860, 1 136 et 1 700 px avec barre dépliée ou réduite. |
| 4.4 | Relevé public des prix, catalogue signé et téléchargement vérifié du helper sans exécution. Le test de réponse conditionnelle 304 utilise un serveur local. |
| 4.5 | Trois lancements alternés par version, douze schémas, profil isolé, même cache et débogage WebView2, sept processus. Médianes base puis candidat, premier affichage des cartes 2,035 puis 2,179 s, mémoire privée engagée 340,29 puis 341,69 Mio et après défilement 342,82 puis 344,49 Mio. Exécutable seul en hausse de 199 122 octets. Les temps individuels varient de 0,98 à 2,19 s. Aucune conclusion de gain. Poids du paquet installé à vérifier. |
| 4.7 | README, journal des changements, notes et versions des manifestes préparés. Le téléchargement public cible encore la dernière version publiée. |

### Consolidation du 14 décembre après le contrôle des pièces Prime

Code applicatif `39d76c6e`, instrumentation des paquets `1fb802e3`. Binaire Windows GNU optimisé de 52 176 483 octets, empreinte SHA-256 `3a3d59a530357bb5fed6f6fad672bb9184a94fd6145e1477ce211a917e12c144`. Compilation du frontend et du binaire, contrôle Cargo, 260 tests JavaScript, 106 tests du cœur et 349 tests Tauri réussis. Sur les onze tests Tauri ignorés par défaut, deux contrôles publics ont ensuite été exécutés avec succès, catalogue signé et téléchargement vérifié du helper sans exécution.

| Critère | Observations |
| --- | --- |
| 2.3, 3.2–3.5, 4.4 | Sur la génération signée `e242b851`, les 602 références commerciales de 165 ensembles ont leurs ducats. Les quatre schémas de Kullervo Prime donnent les mêmes 205 ducats et 113 PL dans Inventaire et Reliques. Le prix de l’ensemble est de 140 PL au relevé testé. Remplacer le schéma par le châssis construit fait passer la quantité d’ensembles échangeables de 1 à 0, Maîtrise compte une pièce construite. Les noms manquants utilisent le titre de la récompense signée. Les prix de ventes gardent la durée du relevé. Sur les deux lots Ash, le redémarrage hors ligne donne 78 PL et 340 ducats, ou un prix inconnu et 340 ducats si le cache manque, est illisible ou périmé. |
| 4.1–4.2 | Inventaire Windows, 19 paires de vues sur 10 catégories, mêmes données fictives, heure fixe, objets en anglais, sombre, 1 136 × 886. Retour du focus dans 19 parcours Rust. Pas de débordement horizontal constaté pour la grille testée à 860, 1 136 et 1 700 px avec et sans menu réduit. Préférences et diagnostic, 30 paires à 1 250 × 850 avec données simulées, puis contrôle natif séparé de la relance des quatre vues sur `09da3324`. Limites de comparaison, interface Electron en anglais et Rust en français, classement de Carrier et des schémas inconnus, fiches Arcanes et Ensembles, accès aux détails de Fonderie et hauteur de la grille Rivens. Aucun constat de parité pixel à pixel. |
| 4.3 | Nouveau profil Windows sans fichier, suivi, stock vide valide, ancien, désactivation, erreur en cours de lecture et fichier tronqué, conservation du dernier stock puis rétablissement et relance. Régressions sur scénarios synthétiques, Yareli 1 → 0 → 1 avec filtre, objectifs nécessitant deux Forma pour un seul en stock et réputation manquante, rang sans ventes et lots Marché, quatre raffinements et taille de groupe. À 650 et 1 200 px utiles, quatre vues Monde et cinq vues Maîtrise comparées à Electron. Les 99 équipements, 47 Incarnons et 264 fragments incomplets coïncident après pagination. Les contrôles sur rendus avec IPC simulés complètent les tests natifs sans les remplacer. |
| 4.5 | Trois démarrages alternés par version, mêmes douze schémas et cache, sept processus y compris WebView2 avec débogage. Médianes base puis candidat, premier affichage 1,055 puis 2,054 s, mémoire privée engagée 378,66 puis 344,07 Mio et après défilement 381,41 puis 346,83 Mio. Durées entre 1,01 et 2,24 s et forte dispersion de mémoire. La mesure inclut la connexion du banc et la navigation. L’exécutable a augmenté de 77 062 octets. Vérifier la dispersion et les tailles installées avant clôture. |
| 4.6 | [Recette Linux intermédiaire](https://github.com/kepos-labs/wfhelper-rust/actions/runs/49211284521) réussie sur `09da3324`. Les résultats de cette révision ne valident pas la consolidation. Rattacher les deux recettes définitives au même SHA dans le relevé de validation. |
