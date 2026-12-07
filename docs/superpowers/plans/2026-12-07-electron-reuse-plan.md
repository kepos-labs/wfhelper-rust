# Plan de réutilisation de WFHelper Electron

> Appliquer les lots dans des branches de travail isolées. Les lots qui ne partagent pas de fichiers peuvent être exécutés en parallèle. Valider chaque lot sur son point d’entrée réel.

**Objectif.** Accélérer la parité avec WFHelper Electron en réutilisant ses scénarios, données, composants et règles utiles. Voir l’[audit de référence](2026-12-07-electron-reuse-audit.md).

**Architecture.** Svelte 5, Tauri 2 et Rust restent la pile de production. Les données existantes continuent de passer par leurs interfaces actuelles. Les tests Electron apportent leurs entrées et résultats attendus aux suites Rust, JavaScript et installées déjà présentes.

## Lot 1 — Scénarios de parité partagés

- [ ] Reprendre les entrées brutes de `e2e/offlineScenario.ts`, les attentes de `e2e/world-{overview,dailies}.spec.ts` et les cas Torid/Nova de `tests/fixtures/world/circuitFixture.ts`. Porter les assertions sur les commandes Monde actuelles et le banc `tauri-desktop/scripts/smoke-linux-desktop.py`. Vérifier une rotation, une panne et l’absence de faux état après une mise à jour.
  - Le repli sur le flux officiel conserve les offres de Darvo. Le test Rust exerce la source et sa rotation, et le scénario de paquet Linux vérifie une panne suivie d’une mise à jour. Ce scénario installé reste à exécuter sur Linux.
  - Les fixtures Circuit et Varzia reprises vérifient les identifiants exacts des adaptateurs et la fusion d’un pack Nova avec son offre directe. Les tests de Maîtrise qui injectent l’ancien cache utilisent explicitement cette source dans leurs profils isolés. Le VPS reste la source normale.
- [ ] Reprendre dans `e2e/syndicates.spec.ts`, `e2e/mastery-{roadmap,breakdown,subsumed}.spec.ts` et `e2e/foundry-warframe-set-chain.spec.ts` un cas significatif par domaine. Vérifier le stock partagé lors des sacrifices, l’XP déjà acquise, le suivi d’un Incarnon et le dédoublonnage des composants. Utiliser les suites Rust et les scripts de recette existants.
- [ ] Reprendre les attentes de `e2e/relic-{reward-order,owned-sort}.spec.ts` et `tests/main/relicRewardOrder.test.ts` avec les suites Reliques Rust et JS. Vérifier l’ordre des six récompenses, les raffinements, les prix inconnus et le cache VPS. Mesurer les divergences et appliquer les corrections confirmées.
  - Les cartes et le détail partagent l’ordre Electron des récompenses. Le tri par raffinement affiche toujours une relique possédée dont le raffinement choisi est à zéro. Les tests de tri couvrent rarité inconnue et égalités. Il reste à rejouer les prix et les raffinements sur le paquet intégré.

## Lot 2 — Captures et calculs de Rivens

- [ ] Réutiliser le manifeste et les quatre captures de `scripts/reward-scan-e2e/fixtures/public/`. Vérifier leur SHA-256, puis exécuter `reward_ocr::recognize_slot_candidates` et le `RewardIndex` sur des images de test et un catalogue local. Conserver les identifiants par colonne. Ajouter un écran sans récompense et des cas en français et anglais selon la langue des objets. Consigner ce qui est synthétique et ce qui provient d’une session réelle.
  - Le rejeu Windows des quatre captures Electron passe dans les chemins OCR et résolution existants, avec un catalogue fictif hors ligne. Il reconnaît 12 cartes sur 14 à la bonne position. La quatrième carte de deux captures reste sans résultat, dont une Forma et un schéma de Grendel Prime. Les essais de lecture supplémentaires et d’élargissement vertical ont donné les mêmes échecs. La commande explicite `cargo test replays_public_electron_reward_captures -- --ignored --nocapture` rapporte les colonnes manquantes. Le contrôle négatif sur une image BMP vide générée pour le test passe via `cargo test blank_frame_has_no_reward_candidates -- --ignored`.
- [ ] Valider le parcours du fichier choisi via `reward_capture.rs` sur Windows installé. Comparer les résultats aux attentes du manifeste et corriger les écarts de recadrage ou de reconnaissance. Mesurer les images non reconnues et les identifiants erronés séparément. Consigner les limites Linux et l’état du test en jeu.
- [ ] Reprendre `config/shared/rivenEndo.ts`, `tests/main/rivenEndo.test.ts` et `tests/fixtures/riven/roll-scan-replay.json`. Intégrer le calcul Endo en lecture seule dans `riven_view.rs` et `Rivens.svelte`, en gardant la valeur inconnue pour une entrée incomplète. Vérifier au minimum rang, relances et valeur absente. Comparer les replays à la notation existante avant de modifier celle-ci.
  - Le calcul Endo est intégré et vérifié sur le binaire Windows avec deux entrées fictives, `515 (estimation)` et `Inconnu`. Les replays OCR n’ont ni jets bruts ni notes de référence et ne permettent pas de vérifier la notation des jets.

## Lot 3 — Inventaire, animaux et composants d’interface

- [ ] Identifier les champs d’inventaire déjà exposés par Rust qui permettent de savoir qu’un objet est équipé, qu’un exemplaire est protégé ou qu’un stock est nécessaire à une recette. Reprendre les cas de `tests/renderer/lib/inventory/safetyRules.test.ts` et les fonctions pertinentes de `safetyRules.ts` et `partConsumers.ts` dans le calcul existant. Les planchers qui protègent les mêmes unités se combinent par maximum. Vérifier qu’aucun état incomplet ne présente un objet comme libre à la vente.
- [ ] Réutiliser `src/data/petTraits.json` et les cas `pet-genetics.spec.ts` et `pets-inventory.spec.ts`. Ajouter la projection des traits à l’inventaire en lecture seule. Tester les variantes et la présence de traits ou de localisation inconnus.
  - La projection est intégrée à Inventaire → Compagnons. Les tests Rust couvrent compagnon, empreinte et données manquantes. La recette Chrome avec IPC simulé vérifie l’affichage des informations, des couleurs et le filtre par nom. Les libellés de traits sans traduction sont repris en anglais.
- [ ] Reprendre une primitive Svelte ciblée, par exemple le sélecteur segmenté, et l’employer dans deux vues où l’interface se répète. Garder la feuille de style actuelle et les dialogues natifs. Vérifier clavier, état actif, focus et thèmes. Pour la langue des objets, reprendre les tests amont sur la séparation interface/catalogue. Étendre l’usage uniquement si le premier port réduit la duplication.

## Lot 4 — Analyse des échanges et simulation de marché

- [ ] Reprendre le calcul FIFO de `src/lib/stats/tradeAnalytics.ts` avec ses tests TypeScript comme oracle. Utiliser le registre Rust existant. Couvrir rachat, revente, coût partiellement connu, vraie valeur zéro et lignes non valorisables. Vérifier le résultat dans la vue Analyse avec un registre fictif.
  - Le rapprochement FIFO est branché sur Analyse des échanges. Il utilise les identifiants et rangs du registre et conserve les montants en centièmes de platine entiers. Les lots mixtes restent sans prix attribué. Les suites ciblées valident achats, revente, échange, coût inconnu et zéro. Sur un NSIS de débogage isolé, le registre fictif de trois transactions importé via la commande Rust affiche deux unités rapprochées, une sans marge calculable, 40 platines de coût et 20 platines de marge. Le paquet de recette a été désinstallé.
- [ ] Reprendre le calcul de `pricingStrategies.ts` et `config/shared/wfmOrders.ts` dans une simulation locale, après intégration du stock disponible du lot 3. Comparer les décisions de prix aux tests amont, dont le cas de quantité insuffisante. Garder les écritures distantes et les comptes dans leur propre chantier.

## Validation et clôture

- [ ] Utiliser `node --test src/*.test.js` dans `tauri-desktop`, les suites Cargo des deux manifestes et `npm run build` pour les chemins touchés. Donner les résultats Windows et Linux des workflows Tauri, dont la montée de version et la conservation des données. Consigner explicitement tout environnement indisponible.
  - Après intégration de Darvo, de l’Endo et du tri des reliques, les suites locales donnent 189 tests JavaScript, 91 tests du cœur Rust et 252 tests Tauri réussis, avec trois tests Tauri ignorés par défaut. Le build Vite aboutit. Le contrôle négatif OCR passe quand on le lance explicitement.
- [ ] Pour chaque lot, citer le fichier source et le commit amont, l’interface Tauri touchée, les tests repris, et les effets observés sur les dépendances et la taille du paquet. Vérifier la licence de chaque ressource importée. Aucun changement de canal de release ni déploiement n’est nécessaire pour effectuer ces lots.
- [ ] Mettre à jour la matrice après exécution avec les éléments effectivement partagés, les adaptations, et les suites rejouées. Garder les modèles OCR et l’éditeur d’overlay complet comme candidats futurs si le corpus fait ressortir un besoin mesuré. Les résultats d’installation et de test en jeu doivent rester identifiables dans le compte rendu.
