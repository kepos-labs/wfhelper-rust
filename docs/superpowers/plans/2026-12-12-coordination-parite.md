# WFHelper Rust — Coordination de la parité Electron

## Mission et référence

Ce plan organise le travail entre trois fils. Il reprend intégralement les critères, scénarios, sous-vues, commandes et preuves du [plan du 8 décembre](2026-12-08-parite-visuelle-toutes-les-vues.md), y compris ses sections 0 à 5. Les [règles du projet](../../../AGENTS.md) et la [méthode de comparaison](../../parite-visuelle.md) s’appliquent aux trois équipes.

Référence Electron figée à `06fa689715b0488eb6345b3b1649425cd5a268c8`. Candidat de départ `55283ba020eb906249cfe2da725bb25dc2b08679` sur `rust/mastery-visual`, intégration sur `rust/test-electron-reuse`. Préserver les travaux locaux, notamment la projection des rangs de mods déjà en cours. Conserver Tauri 2, le cache VPS et les identifiants canoniques. Aucune publication, aucun tag, aucune promotion de main.

## Responsabilités et échanges

| Fil | Responsabilité | Livrable de chaque lot |
| --- | --- | --- |
| Coordination | Prioriser, répartir les fichiers, intégrer les vues Svelte et les contrats validés, arbitrer les écarts et surveiller les paquets | Diff relu, scénario rejoué sur le candidat intégré, commit cohérent, résultat par SHA |
| Parité visuelle | Comparer les deux applications, identifier les composants réutilisables, reproduire les écarts et contrôler les corrections | Paires de captures locales, mesures et scripts reproductibles, liste des écarts classés par impact |
| Backend | Vérifier les calculs, projections Rust, commandes Tauri, cache et migrations au regard des sources Electron | Contrat JSON avant intégration, code ciblé, tests métier et limites de validité |

1. Au début du lot, la coordination relève branche, SHA, modifications locales et état des recettes. Elle lit le dernier compte rendu de chaque fil, nomme un responsable pour chaque fichier et donne un scénario attendu. Vérifier la révision Graphify contre les sources figées avant toute reprise.
2. Les équipes avancent en parallèle sur des périmètres disjoints. Utiliser des profils synthétiques, ports et sorties de build isolés sur D:. Si deux modifications doivent toucher le même fichier, les séquencer ou isoler les travaux selon les règles Git du projet. Les équipes ne publient rien. La coordination relance les fils terminés avec le lot suivant.
3. Le backend annonce les champs, unités, sémantique du zéro et du champ absent, source, compatibilité et coût. Le fil visuel fournit la vue, les actions, le résultat de référence, le résultat observé, les dimensions utiles, la langue, les données et le chemin des preuves. Sur un arbre modifié, indiquer aussi les fichiers concernés et l’identité du build.
4. La coordination reproduit le défaut, adapte le frontend, vérifie les cas nominaux et dégradés, puis demande une contre-vérification du même candidat. Une modification ultérieure invalide les preuves des parcours affectés. Consolider les lots avant de pousser un seul candidat sur la branche de test.
5. Si un fil s’arrête, lire son état et ses derniers résultats avant de le relancer. Ne jamais déduire une validation de son silence. Ne versionner aucun identifiant de chat, inventaire, journal, capture personnelle ou secret.

## Ordre de travail

Traiter dès maintenant les anomalies transversales découvertes. Les validations de clôture suivent les priorités ci-dessous. Le travail de fond des deux équipes peut anticiper le lot suivant.

| Lot | Contrôle visuel | Contrat ou calcul à vérifier | Critère d’intégration |
| --- | --- | --- | --- |
| A · En cours | Assistant sans inventaire → Reliques → Marché, puis reconnexion | Stock absent, zéro confirmé, rangs de mods, piles et copies, catalogues et prix par lot | Aucune fausse quantité, raffinement consultable, prix unitaire juste, rang maximal distinct des rangs possédés |
| B · Prioritaire | Monde, Syndicats, Maîtrise, toutes les sous-vues et fiches | Cycles, alertes, sacrifices partagés, dénominateurs, scans et éclats | Clore chaque écart du premier lot du 8 décembre, dont le même instantané dans les deux applications |
| C · Collection | Tableau de bord, Inventaire, Fonderie, Reliques et Wiki | Réservations, prix, ingrédients, acquisition, probabilités et décors | Même ordre, mêmes objets et variantes, retour du focus, persistance, disponibilité des ensembles indépendante du filtre |
| D · Données | Statistiques, Marché, Analyse des échanges, Rivens | Périodes, cache VPS frais ou périmé, offres et variantes, FIFO, notes | Même résultat sur les scénarios du plan initial, compte simulé et aucune mutation réelle |
| E · Suivi | Analyse de partie, Missions, Réglages, assistant complet | Journaux synthétiques, historique, préférences, langues et sources de collecte | Import, redémarrage, cas d’échec et reconnexion vérifiés par plateforme |
| F · Fenêtres | Détachements, notifications, aide, overlays de sélection, récompenses, Rivens et Arbitrages | Raccourcis, géométrie, événements, OCR FR/EN de une à quatre cartes | Rejeu multi-échelles et cas ambigus, annulation et réouverture, puis preuve en jeu distincte |

## Préversion 0.1.6 — Résilience

Terminer les contrôles autonomes des [lots 3 à 9](2026-12-12-resilience.md) sur le même candidat. Le dernier test demandé au joueur pour la préversion est l’OCR en fissure. Conserver les écarts de parité dans le suivi. Les mesures historiques ci-dessous conservent le numéro du binaire testé.

## Préversion 0.1.7 — Fiabilité des données et des choix

Le [plan de développement du 14 décembre](2026-12-14-inventaire-valorisation.md) fixe le périmètre actuel de la 0.1.7 et répartit les travaux suivants entre 0.1.8 et 0.1.9. Les contrôles ci-dessous restent des références de régression.

Ce jalon reprend les sept critères des lots A et B initialement prévus pour la 0.1.6. Rejouer la migration depuis la 0.1.6 après sa publication et conserver le contrôle historique depuis la 0.1.5.

### Contrôles locaux après le gel du candidat 0.1.6

- Inventaire, 966a9a50. À 950 et 1 500 px, la liste et les cartes rendent 12 copies réparties entre les rangs 0, 2, 3 et inconnu. Les catégories filtrées totalisent chacune 6 copies après déduplication. Le plafond de 3 fourni par l’inventaire reste disponible hors connexion.
- Maîtrise, a5f0debc. La fiche du Daikyu et les totaux affichent 401 Rubedo pour 300 requis. Les réservations retiennent 300 unités après redémarrage. Le Forma et les deux Neurodes possédés sont inclus. Les schémas de cellule Orokin, Frost Prime et Rhino Prime ont des libellés distincts.
- Marché, contrôle de l’interface Svelte compilée avec offres et ventes synthétiques. Ouvrir un mod R10 en cartes, puis Marché et Statistiques. Vérifier R10 sur 90 jours, aucune vente R10 sur 48 heures malgré des ventes R0, et aucun transfert du graphique R0 au rang 5 absent des deux périodes. Revenir aux offres, sélectionner R0 et vérifier le lot de deux à 14 pl avec un plafond unitaire de 6 puis 7 pl. Un seul chargement de l’historique à chaque largeur. L’initialisation depuis le rang des offres diffère du choix automatique de R0 dans Electron 06fa6897. Écart à soumettre lors de la revue de parité.

- Marché, exécutable Windows GNU optimisé sur profil isolé. Le 12 décembre 2026, la consultation de Serration a rendu 89 observations au rang 10 et 38 au rang 0 sur 90 jours, puis 13 au rang 10 et aucune au rang 0 sur 48 heures. Contrôler les quantités du relevé courant plutôt que figer ces nombres. Comparer les six valeurs du dernier chandelier et du canal au JSON public, vérifier la séparation des barres de volume et le survol aux deux extrémités. Comme dans Electron, les observations sont équidistantes même en présence de créneaux sans ventes.

Ces contrôles ne couvrent pas les paquets de la 0.1.7. Le filtrage du prix unitaire des lots a été testé sur des offres synthétiques.

| Critère bloquant | Preuve attendue sur le candidat | État au cadrage |
| --- | --- | --- |
| 1. Premier lancement | Avec le helper installé sans export, rester en attente, réessayer, choisir un JSON ou confirmer explicitement le suivi. Tester aussi le mode sans inventaire puis la reconnexion, et le maintien du dernier stock valide après un fichier tronqué. | Assistant vérifié sur profils synthétiques, recette Windows adaptée à rejouer |
| 2. Inventaire et Fonderie | Même stock avant et après regroupement des mods. Distinguer rang 0, rang inconnu et plafond, dédupliquer les copies miroir et vérifier les piles. Yareli doit passer de fabricable à non fabricable puis revenir après restitution du schéma, avec et sans filtre. | Rangs intégrés en local, écart ItemCount en traitement |
| 3. Monde | Vérifier les quatre sous-vues à deux largeurs, horaires et alertes, repli des sections, Circuit séparé des cycles, persistance des tâches, ouverture et fermeture des fiches de récompenses et de Baro. | Comparaison B en cours |
| 4. Syndicats | Deux objectifs nécessitant deux Forma avec un seul en stock doivent indiquer un manque. Si la réputation manque, conserver les coûts déterminables et signaler tout total incomplet. Vérifier après redémarrage. | Écart sur réputation absente à traiter |
| 5. Maîtrise | Comparer les cinq sous-vues et justifier chaque écart de dénominateur par identifiant sur un même instantané. Vérifier XP, objectifs, éclats, Codex et Incarnon, y compris les données absentes. | Audit B en cours |
| 6. Planificateur et Marché | Pas de zéro fictif sans inventaire. Garder le raffinement en changeant la taille de l’escouade. Garder le rang en passant de 90 jours à 48 heures sans ventes. Vérifier prix unitaire des lots, cache VPS et repli hors ligne. | Correctifs locaux, contre-vérifications partielles |
| 7. Distribution | Même SHA pour Windows NSIS, Linux DEB et AppImage. Installation neuve, migration depuis 0.1.5, conservation des préférences, redémarrage, tests ciblés, comparaison du poids, de la mémoire et des temps d’ouverture. | En attente du candidat consolidé |

La coordination inscrit pour chaque ligne le SHA testé, les résultats et les limites. Le candidat est prêt à proposer quand les sept lignes sont vérifiées et que les défauts bloquants sont corrigés. Tout risque de perte de données, de stock ou prix erroné, de blocage au démarrage ou de régression empêchant un parcours du jalon empêche le feu vert.

Les autres écarts visuels, les fonctionnalités encore absentes des lots C à F et la validation en jeu des overlays restent suivis dans le projet global. Une régression connue introduite par le candidat reste à examiner. Préparer un bilan des changements cumulés depuis 0.1.5, des limites, des preuves et des points à tester. Attendre une autorisation distincte pour publier et mettre à jour le README de main lors de la publication.

## Relevé du 12 décembre avant les recettes de migration

| Critère | Vérification locale et limites |
| --- | --- |
| 1 | Assistant sous Edge à 650 et 1 200 px, attente, reprise, JSON annulé, erroné et valide, suivi explicite et choix sans inventaire. Scénarios synthétiques dans D:/Temp/wfh-integration-rank-1212/final.json. Attente du premier fichier à rejouer sur installation Windows. |
| 2 | Cartes de mods à 710, 800, 801 et 1 450 px, quantité par rang et retour du focus. Hauteur de 330 px contre 329 dans Electron. Piles et identifiants miroir contrôlés séparément dans le cœur et Tauri. Yareli vérifiée dans D:/Temp/wfh-combined-foundry-retry.log. Offres par rang encore absentes. |
| 3 | Comparaison des quatre sous-vues à 650 et 1 200 px. Contrôles de bornes sur Arbitrages, Baro et Cycles. La fiche de prime affiche 5–15 et la probabilité de la table (25 %). La fiche Electron indique 0,3 %, écart à conserver dans le suivi. D:/Temp/wfh-016-world-pair et D:/Temp/wfh-bounds-64fb9435-1212. |
| 4 | Après redémarrage du profil de test, deux objectifs, quatre paliers et 1/2 Forma. Réputation absente avec rang connu, coûts préservés. Rang absent, total incomplet. Tests du cœur sur les deux sacrifices et comparaison avec données simulées dans D:/Temp/wfh-qa2-coord-01a269f3/lot-B.md. |
| 5 | Sur le catalogue figé, 819 équipements. Deux Nécramechs et Sirocco reclassés, alias résolus avant filtrage des entrées hors catalogue. Jeu commun de cinq entrées créditées pour 28 000 XP. Avec profil synthétique chargé, 1/1 837 dans le Codex et les mêmes 264 fragments incomplets, toutes pages confondues. Sans profil, ne pas déduire zéro. D:/Temp/wfh-codex-64fb9435-f82d/after-check. |
| 6 | Lith A1 reste exceptionnelle à quatre joueurs. Le rang 10 sans ventes reste sélectionné sur 48 heures. Chez Baro, les quatre raffinements distinguent une quantité absente et un zéro observé. Preuves D:/Temp/wfh-integration-rank-1212 et D:/Temp/wfh-baro-1797075621770. Cache VPS à confirmer sur les paquets. |
| 7 | Numéro de candidat 0.1.6. Migration depuis les paquets publics 0.1.5 ajoutée aux recettes historiques, empreintes vérifiées contre GitHub. Les résultats du candidat précédent et du ZIP local ne valent pas validation du nouveau SHA. |

### Comparaison Windows du 12 décembre

Exécutables optimisés construits localement avec la même chaîne GNU, référence 0.1.5 `e33ba70f` et candidat 0.1.6 `59544e1d`. Deux séries de 3 puis 5 lancements alternés par version, nouveau profil WebView2 et même petit inventaire synthétique. Médianes des huit passages, avant le correctif de relance sans inventaire. Le temps de démarrage inclut la connexion de l’outil de mesure à WebView2. Les séries donnent des tendances opposées, donc la différence de démarrage ne prouve pas une régression reproductible.

| Mesure | 0.1.5 | 0.1.6 |
| --- | ---: | ---: |
| Exécutable Windows en octets, hors DLL | 48 173 568 | 48 613 376 |
| Navigation disponible en ms | 619,6 | 660,8 |
| Ouverture Maîtrise en ms | 43,8 | 45,4 |
| Mémoire privée de l’arbre au démarrage en Mio | 257,3 | 263,9 |
| Après Maîtrise en Mio | 293,5 | 296,3 |
| Après Inventaire en Mio | 302,8 | 306,0 |

Au démarrage, le processus graphique WebView2 passe de 145,0 à 152,8 Mio privés et Rust de 15,2 à 15,4 Mio. Ce chiffre ne mesure pas la VRAM. Preuves locales sous D:/Temp/wfh-candidate-59544e1d, comparison.json et comparison-2.json. Le même binaire avec deux objectifs au rang 2, un Forma et 5 000 crédits affiche 1/2, 95 000 manquants et réputation inconnue. Vérification du zéro explicite et du rang connu dans forma.log. Le test installé Windows vérifie désormais ces deux informations séparément. La migration depuis les paquets publics reste à confirmer sur le dernier SHA.

## Vérifications des lots C et D du 12 décembre

Base de comparaison Electron 06fa6897. Graphify f0956692 identifie InventoryOrderBookPanel, identique dans la référence. Tests Windows locaux avec données synthétiques, sans publication.

| Parcours | Correction et preuve | Écart ou vérification restante |
| --- | --- | --- |
| Inventaire → Marché 3b5273e1 | À 650 et 1 200 px utiles, la carte R3 affiche 16 p. R0 et R10 donnent 7 et 21 p, R4 reste vide. Échap rend le focus à la carte, le Marché conserve R3. D:/Temp/wfh-396-orders/check.mjs et final-*.log. | Le panneau couvre les cartes de mods à rang connu. La liste garde sa fiche. Publication d’annonces et profils non intégrés au panneau. |
| Fonderie a42a3f3c | Recherche récursive limitée comme collectRecipeMaterialNames. Tests Rust Yareli, Tellurium, cycles, ambiguïté et coûts. | Confirmer le filtre Ensembles dans le paquet. |
| Maîtrise → Wiki b079876f | Butcher conserve les scans par identifiant, la classe et les 13 planètes typiques. À 650 et 1 200 px, hauteurs de panneau conformes. D:/Temp/wfh-wiki-lot-c-39688177/checks.cjs. | Fiche plus courte d’environ 16 px. Le Wiki direct ne connaît pas les scans sans transfert. |
| Analyse des échanges 39c6ac83 | Les dates ISO du registre sont comparées par instant. Une vente à 11 p précédant un achat à 6 p donne zéro unité rapprochée et une marge inconnue aux deux largeurs. D:/Temp/wfh-396-orders/fifo-*.log. | Le tableau de bord a été contrôlé par test de projection mensuelle et chronologie. Rejouer sur paquet. |

Build Vite et 221 tests JavaScript réussis sur 39c6ac83. Suite Tauri Windows commune du lot C, 309 réussis, 9 ignorés. Les contrôles de rendu utilisent Edge avec commandes simulées. Les résultats des installateurs de la Preview 39688177 ne couvrent pas ce lot.

## Vérifications des lots D et E du 12 décembre

Référence 06fa6897. Graphify f0956692, sources contrôlées dans RivensView, RivenFinder, veiledRivenGroups et missionRewardsHistory. Données de test uniquement.

| Parcours | Preuve locale | Restant |
| --- | --- | --- |
| Rivens c1450968 | Exécutable Windows de développement, quatre Braton Ignicron, rang omis affiché à zéro, deux défis communs, contrainte visible. D:/Temp/wfh-c779-rivens/both.log. Rendu Edge à 650 et 1 200 px utiles, sélecteur Braton, similarité et malus obligatoire dans le sous-dossier final. | Catalogue et annonces du Finder simulés. Recommandations, vérification en ligne et OCR en jeu restent ouverts. |
| Statistiques 1951383e | Même exécutable. Import de deux jours et vente de Forma à 25 platines. Passage archive → registre vide → archive sans écriture de transaction dans le registre. | Contrôle du paquet installé et comparaison des graphiques. |
| Missions 00f3dd50 | D:/Temp/wfh-195-missions, scénario Edge à 650 et 1 200 px. Identifiants identiques à Electron aux seuils 7 et 30 jours. Le filtre Forma donne 240 Plastids et aucune cellule orokin. | Relevés simulés. Le suivi réel reste à éprouver. |

Suite locale de développement Windows, 313 tests Tauri réussis et 9 ignorés, 106 tests du cœur réussis. Build Vite et 224 tests JavaScript réussis après le lot Missions. Aucun résultat de paquet antérieur ne couvre ces changements.

## Analyse de partie et contre-vérifications du 12 décembre

Référence 06fa6897. Graphify f0956692, arbiCompare.ts vérifié. Réemploi direct des calculs arbiChartData, arbiCadence, arbiDroneCadence et arbiMath de la référence. Preuves locales sous D:/Temp/wfh-30fa-analysis.

| Parcours | Contrôle effectué | Limite |
| --- | --- | --- |
| Profit-Taker 6b64c898 | Edge, 650 et 1 020 px utiles, 1:59.999 et 2:00.001 séparés de −0,002 s. | Historique synthétique, largeur utile plafonnée à 1 020 px. |
| Arbitrages 6b64c898 | Comparaison de 13 mesures aux deux largeurs. Exécutable Windows de développement, noms Alpha et Beta, chronologie, filtre par étiquette, Vitus zéro et estimation distingués. | Scénarios de Vitus consultables, édition de la quantité réelle non intégrée. |
| Missions et archives 6b64c898 et 82b85c79 | full.mjs vérifie les libellés de Forma et Forma Umbra et la vente de 2023 à 25 p dans l’archive, sans écriture dans le registre. Projection de 1 082 correspondances de schémas issue du générateur versionné. | Tests avec fichiers synthétiques sur Windows. |
| Rivens b0c26e89 | Edge 650 et 1 200 px, recherche Ignicron puis Voilés, accès à la 21e offre, aucune annonce conservée après erreur. | Contrat marché simulé. |

Build Vite, 227 tests JavaScript, 315 tests Tauri réussis et 9 ignorés. Les contrôles natifs des historiques précèdent le dernier durcissement des bornes des séries, couvert par la suite Rust. La validation des installateurs est distincte.

## Saisie du Vitus et réglages initiaux

- d93514ec reprend le modèle de probabilité de la référence et conserve les corrections locales par identifiant de partie et horodatage. Test Windows sur deux parties synthétiques, saisie de 6, changement du comparateur et du filtre, réimport, zéro, effacement et restauration. Rendu Edge vérifié à 650 et 1 200 px utiles. Sur une fenêtre de 2 560 px, Analyse de partie plafonne à 1 280 px comme la référence. Missions utilise la même règle, à contre-vérifier.
- 473a575a ouvre Général sur profil neuf et conserve la dernière rubrique. Le délai des rappels neuf est de cinq minutes. Un contrôle a retrouvé dix minutes sur un profil existant et s’est arrêté avant écriture. Le binaire de recette avec identifiant Tauri distinct a conservé douze minutes après navigation. Distinguer profil WebView2 et dossier natif Windows. Rediriger APPDATA seul ne suffit pas pour isoler le second.
- Preuves locales D:/Temp/wfh-55f7-vitus, isolated-test.log, arbi-650.json, arbi-1200.json, settings.log. 228 tests JavaScript, 316 tests Tauri réussis et 9 ignorés. La recette Linux sélectionne maintenant explicitement la rubrique Inventaire dans les réglages avant de vérifier AlecaFrame. Syntaxe Python vérifiée, passage installé à confirmer.

## Langue des noms d’objets

Sur 6d48c45a, le générateur associe 7 011 identifiants à une clé directe. Les 15 dictionnaires Electron de la référence et la liste de gameLanguage.ts ont été vérifiés. Les données JSON occupent 7 810 022 octets et les flux zlib produits à la compilation 1 454 759 octets, hors index et exécutable. Une seule table traduite reste en cache dans la fenêtre. La traduction ne change ni les clés de marché ni les stocks.

Preuves locales sous D:/Temp/wfh-f2d-language. Profil Windows Tauri distinct, douze unités de Tellure retrouvées par le nom français en automatique, anglais, français et allemand, avec repli anglais. Rendu des rubriques de réglages à 650 et 1 200 px utiles. 230 tests JavaScript et 320 tests Tauri réussis, 9 ignorés. Les tests du résolveur couvrent les 15 langues. La vérification des noms dans chaque vue reste partielle, notamment pour Fonderie et Maîtrise. Noms composés, interface et OCR restent des parcours distincts.

## Récompenses et schémas localisés

Sur b7531a42, le patron BlueprintAndItem suit services/itemDatabase.ts de la référence. La projection de 1 632 schémas inclut les 550 produits supplémentaires ayant une clé de dictionnaire. Le libellé de récompense traduit reste distinct du nom canonique utilisé pour le marché et le Wiki. Le multiplicateur 2X est conservé.

Preuves locales sous D:/Temp/wfh-7293-labels. strict.mjs ouvre Axi A22 dans le binaire de développement Windows avec inventaire synthétique et catalogue WFCD. Les six libellés de la première fiche et la recherche du lot de deux Forma sont vérifiés en français, espagnol et anglais. Les scénarios Edge à 650 et 1 200 px avec et sans stock emploient des prix simulés pour vérifier l’expiration et le maintien des ducats. L’overlay en mission et la reconnaissance de texte restent à vérifier séparément.

Le correctif 5c3c1312 rétablit le zéro de la source dans le champ Vitus après une saisie rejetée de −4. Rejeu Edge à 650, 1 200 et 2 560 px. Build Vite, 231 tests JavaScript et 321 tests Tauri réussis, 9 ignorés.

## Registre et clôture

Pour chaque vue et sous-vue, consigner le statut (à vérifier, reproduit, corrigé localement, vérifié sur paquet, écart accepté), le SHA, la plateforme, la source des données, les états, les largeurs, les interactions et le chemin local des preuves. Reprendre les preuves datées du plan initial uniquement pour les parcours inchangés. Une différence de thème ou de langue limite la comparaison. Tout pourcentage doit préciser son dénominateur et les états manquants.

- [ ] Rejouer les scénarios du plan initial et les régressions remontées par les deux fils, avec revue croisée. Aucune exclusion implicite.
- [ ] Vérifier sur le même SHA les paquets installés Windows NSIS et Linux DEB/AppImage, le premier démarrage, la mise à niveau, la persistance et le fonctionnement hors ligne. Corriger les échecs et recommencer les recettes concernées.
- [ ] Mesurer poids installé, mémoire de l’arbre de processus et temps d’ouverture à conditions comparables. Conserver les preuves hors Git et préciser la méthode.
- [ ] Valider séparément en jeu les overlays. Une simulation ou une CI verte ne suffit pas.
- [ ] Auditer chaque exigence du plan du 8 décembre et de ce plan. Clôturer seulement sur preuve ou acceptation explicite par l’utilisateur de chaque écart restant.
