# Porter un écran de WFHelper Electron à l’identique dans WFHelper Rust

La référence est l’interface Electron de la version visée, dans l’état montré par l’utilisateur. « 1:1 » couvre ce que la personne voit, ce qu’elle peut faire et ce qu’elle retrouve après son action. Le choix de Tauri et Rust concerne l’implémentation. Il n’autorise pas à redessiner le produit.

## 1. Établir la référence avant le premier changement

- Noter la version ou le SHA Electron, la vue et le chemin réel pour y arriver. Ouvrir la vue, descendre en bas de page et exercer les sous-onglets, sections, filtres, sélecteurs et fenêtres concernés. Si le binaire et les sources présentent deux comportements différents, identifier la variante demandée. Utiliser les captures fournies pour lever le doute.
- Interroger Graphify sur la vue Electron dans le graphe de `kepos-labs/wfhelper-rust`. Relever les composants, modules de calcul, données, appels IPC et tests liés. Noter le SHA indexé. S’il diffère de la référence Electron ou du candidat Tauri, vérifier les fichiers concernés au bon commit ou comparer leurs blobs Git. Poursuivre la lecture directe lorsque le graphe ne couvre pas un chemin.
- Lire la vue parente **et** les composants qu’elle appelle. Relever les règles de [thème](../src/styles/tokens.css), de [composants](../src/styles/components.css) et de [mise en page adaptative](../src/styles/responsive.css), y compris les polices et icônes réellement utilisées. Retrouver la condition qui masque un élément ou change le nombre de colonnes.
- Dresser une courte liste de correspondances pour le lot, dans les notes de travail ou la PR. Pour chaque état, consigner le chemin Electron, le contenu et l’action attendus, l’emplacement Tauri à adapter et la vérification prévue. Préciser ce qui est repris directement et quelles dépendances Electron doivent être raccordées aux commandes et préférences Tauri existantes.

## 2. Comparer à conditions égales

1. Utiliser le même jeu de données et la même horloge pour les deux rendus. Réutiliser les [scénarios hors ligne](../e2e/offlineScenario.ts) lorsque possible. Aligner langue de l’interface et des objets, thème, police, zoom, échelle système, barre latérale, sections ouvertes et position de défilement. Les compteurs et les prix doivent pouvoir être comparés.
2. Mesurer la **largeur utile du contenu** en pixels CSS ainsi que la taille de fenêtre. Deux captures de même résolution peuvent avoir des largeurs utiles différentes. Comparer au format signalé par l’utilisateur, puis de part et d’autre du changement de colonnes observé. Les formats du [banc Electron](../e2e/electronTestHarness.ts) donnent des cas supplémentaires pour les fenêtres étroites et le zoom.
3. Prendre une paire Electron/Tauri pour chaque état qui change le rendu. Commencer par la vue initiale, puis vérifier son état après interaction. Pour une page longue, comparer aussi les sections sous le premier écran. Pour un dialogue, capturer l’objet ouvert depuis sa carte. Une copie personnelle reste en local hors du dépôt. Utiliser des données synthétiques pour les preuves partagées.

## 3. Porter le rendu et les interactions

- Reprendre, dans cet ordre, la structure des sections, la grille et ses seuils, les composants partagés, puis les styles. Mesurer les colonnes, l’alignement, la largeur des cartes, les marges, la typographie, les bordures, les couleurs et les états de survol/focus. Reprendre les valeurs du code Electron quand elles s’appliquent.
- Reproduire les limites du contenu. Identifier ce qui appartient au résumé, à la section dépliée ou à la fiche. Une commande disponible dans le backend n’est pas à elle seule une raison de l’afficher. Les commandes propres à Rust restent accessibles à l’endroit convenu avec l’utilisateur.
- Suivre l’objet par son identifiant jusqu’au composant ouvert. Vérifier la distinction objet/relique, les conditions d’affichage, le clic sur l’image et le libellé, Échap, le retour du focus et la position de défilement. Couvrir les états chargé, vide, en erreur ou périmé lorsqu’ils modifient ce parcours. Les contrôles doivent rester utilisables au clavier.

### Repères pour les écarts déjà rencontrés

| Parcours | Sources Electron à ouvrir | Observation qui décide de la parité |
| --- | --- | --- |
| Monde → Vue d’ensemble | [WorldView](../src/views/WorldView.svelte), [résumé hebdomadaire](../src/components/world/WorldWeekOverview.svelte) | Les quatre onglets, l’ordre des sections et le contenu du résumé correspondent. Vérifier Cycles avec un instantané **qui contient aussi le Circuit**. Les rotations du Circuit figurent uniquement aux emplacements de la référence. Vérifier aussi les contrôles d’alerte et les échéances de moins et de plus de 24 h. |
| Monde → Quotidien / Hebdo | [DailiesTracker](../src/components/world/DailiesTracker.svelte), [scénarios quotidiens](../e2e/world-dailies.spec.ts) | Comparer les groupes ouverts et repliés, leur ordre sur une ou deux colonnes, la recherche, la personnalisation et le résultat d’un cochage. |
| Monde → Circuit / Résurgence → objet | [ouverture depuis Monde](../src/views/WorldView.svelte), [fiche objet](../src/modals/ItemDetailModal.svelte), [base du dialogue](../src/modals/DetailModalBase.svelte) | Cliquer sur Rhino, Ack & Brunt ou Hydroid Prime avec des données maîtrisées. Comparer vignette, badges, description, historique Baro, composants, arbre de fabrication, Wiki et marché, y compris les champs conditionnels. Vérifier que la fermeture ramène à la carte d’origine. Un champ manquant garde ce parcours en parité partielle. |
| Maîtrise → Collection | [MasteryView](../src/views/MasteryView.svelte), [répartition par catégorie](../e2e/mastery-breakdown.spec.ts) | Descendre du bilan jusqu’aux cartes. Comparer les totaux, les filtres pendant le défilement et l’ouverture de la fiche. |
| Syndicats → rang visé | [SyndicatesView](../src/views/SyndicatesView.svelte), [scénario des rangs](../e2e/syndicates.spec.ts) | Comparer les groupes, un rang maximal et un objectif à plusieurs paliers. Vérifier la position des crédits et objets, puis le total lorsque deux objectifs consomment la même ressource. |

## 4. Décider si le lot est terminé

- Afficher les captures appariées côte à côte, puis les superposer à taille réelle ou produire un diff d’images. Examiner les différences. Pour une géométrie contestée, relever aussi les rectangles des éléments et le nombre de colonnes. Stabiliser les données qui évoluent avant de neutraliser une zone. Documenter précisément tout masque ou écart de rendu dû à la plateforme.
- Convertir les écarts qui peuvent revenir en assertions observables. Exemples : liste exacte des sections, absence d’un objet dans la mauvaise section malgré sa présence dans le jeu de données, retour du focus ou passage de deux colonnes à une à la largeur attendue. Les [comparaisons d’images Electron](../e2e/visual-baselines.spec.ts) ne couvrent que certains écrans. Ne pas remplacer une référence par la capture Tauri pour faire passer un test.
- Vérifier le point d’entrée réel dans le build Tauri. Une fixture navigateur peut valider la géométrie ou une interaction. Le binaire valide en plus le moteur de rendu de la plateforme et les données renvoyées par Rust. Pour une comparaison à 100 % sur Windows et Linux, relever les preuves sur les deux plateformes.
- Pour chaque cas, marquer **conforme**, **écart constaté**, **écart demandé par l’utilisateur** ou **non vérifié**. Donner la preuve et l’écart précis. « 1:1 vérifié » est réservé au périmètre et à la plateforme où chaque cas a effectivement été comparé et où il ne reste aucun écart visuel ou fonctionnel. Un écart accepté reste nommé comme adaptation.

Format court pour transmettre le résultat d’un lot :

```text
Vue / action / état :
Electron (version ou SHA) / build Rust (SHA et changements locaux éventuels) :
Plateforme / fenêtre / largeur utile / zoom / jeu de données :
Preuve Electron / preuve Rust :
Comparaison et test du parcours :
Résultat / écarts ouverts ou adaptations demandées :
```
