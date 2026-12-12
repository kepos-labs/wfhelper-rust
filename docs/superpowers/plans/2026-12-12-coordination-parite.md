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

## Registre et clôture

Pour chaque vue et sous-vue, consigner le statut (à vérifier, reproduit, corrigé localement, vérifié sur paquet, écart accepté), le SHA, la plateforme, la source des données, les états, les largeurs, les interactions et le chemin local des preuves. Reprendre les preuves datées du plan initial uniquement pour les parcours inchangés. Une différence de thème ou de langue limite la comparaison. Tout pourcentage doit préciser son dénominateur et les états manquants.

- [ ] Rejouer les scénarios du plan initial et les régressions remontées par les deux fils, avec revue croisée. Aucune exclusion implicite.
- [ ] Vérifier sur le même SHA les paquets installés Windows NSIS et Linux DEB/AppImage, le premier démarrage, la mise à niveau, la persistance et le fonctionnement hors ligne. Corriger les échecs et recommencer les recettes concernées.
- [ ] Mesurer poids installé, mémoire de l’arbre de processus et temps d’ouverture à conditions comparables. Conserver les preuves hors Git et préciser la méthode.
- [ ] Valider séparément en jeu les overlays. Une simulation ou une CI verte ne suffit pas.
- [ ] Auditer chaque exigence du plan du 8 décembre et de ce plan. Clôturer seulement sur preuve ou acceptation explicite par l’utilisateur de chaque écart restant.
