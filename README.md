# WFHelper Rust

Compagnon Warframe non officiel pour Windows. Ce fork de [WFHelper 2.1.1](https://github.com/WFHelper/WFHelper/tree/v2.1.1) porte l’interface vers **Tauri 2 et Svelte**, avec les modèles et les accès aux données en Rust.

## Installation

Téléchargez `WFHelper-Rust-0.1.0-windows-x64-setup.exe` dans les [Releases de Kêpos Labs](https://github.com/kepos-labs/wfhelper-rust/releases). Cette préversion est destinée à **Windows x64**, utilise WebView2 et propose un installateur non signé. Les paquets Linux sont prévus avec une validation séparée.

Au premier lancement du build de développement, l’assistant propose le suivi de l’instantané local du helper sous Windows, l’import d’un inventaire JSON compatible et le mode **Continuer sans inventaire**. Sous Windows, le bouton d’aide ouvre la page officielle du helper. L’assistant est aussi accessible depuis **Réglages → Source d’inventaire**, qui indique la date du dernier instantané accepté et son état.

Sans inventaire, les vues Monde et Marché public restent accessibles. Les quantités possédées et les calculs basés sur le stock nécessitent un instantané. Le téléchargement automatique du helper, l’import du cache chiffré AlecaFrame et la collecte directe sous Linux ne sont pas inclus dans ce build.

## Fonctionnalités et parité

Les chiffres donnent un ordre de grandeur par parcours face à WFHelper 2.1.1 sur Windows. Les fonctions en cours et les validations restantes figurent à côté des parcours disponibles.

| Catégorie | Parité estimée | Disponible dans la préversion | Écart principal |
|---|---:|---|---|
| Tableau de bord | ~75 % | Cycles, fissures, Baro, Fonderie et résumés des historiques. | Valorisation du stock, alertes Marché et réglages par bloc. |
| Inventaire | ~85 % | Recherche, liste et cartes, ensembles Prime, pièces manquantes, réserves et liens Marché/Wiki. | Valorisation globale, couverture des catégories et icônes. |
| Fonderie | ~90 % | Recettes, composants imbriqués, fabrications en cours, objectifs et liste à récolter. | Couverture des recettes et cas particuliers. |
| Maîtrise | ~80 % | Collection, feuille de route, planification, Codex et Incarnon. | Couverture des acquisitions, du Codex et des données Incarnon incomplètes. |
| Statistiques | ~75 % | Import et suivi d’un fichier, courbes, soldes et export. | Collecte en conditions réelles et validation des changements de jour. |
| Monde | ~80 % | Cycles, fissures, activités, arbitrages, primes, Circuit, Baro et suivi local. | Couverture des rotations, des vendeurs et des notifications. |
| Syndicats | ~85 % | Réputation, réserves quotidiennes, objectifs de rang et sources des sacrifices. | Vérification de toutes les factions et de leurs plafonds. |
| Marché | ~55 % | Offres publiques, carnet paginé, variantes, fiches, favoris et seuils locaux. | Historique des ventes et parcours connectés. |
| Analyse des échanges | ~85 % | Import, filtres, agrégats, comparatif annuel et exports CSV/JSON. | Rapprochement et comparaison sur un historique réel. |
| Reliques | ~90 % | Planificateur, raffinements, chances en escouade, valeurs estimées, sources et aperçu. | Couverture des cotations et validation de l’overlay pendant un vote réel. |
| Wiki | ~85 % | Recherche par objet, lieu ou ennemi, avec liens contextuels. | Couverture des sources d’acquisition. |
| Rivens | ~75 % | Mods voilés et dévoilés, notation, simulation de rang et offres publiques. | Historique des relances et scan en overlay. |
| Analyse de partie | ~80 % | Arbitrages, Profit-Taker, comparaisons, notes et suivi de fichiers. | Suivi en direct et rejeu complet sur des sessions réelles. |
| Missions | ~65 % | Historique, dernier relevé, rejeu et suivi du journal. | Collecte automatique des nouvelles récompenses en jeu. |
| Réglages | ~65 % | Source d’inventaire, thèmes, échelle du texte et paramètres d’overlay. | Notifications, démarrage avec le jeu et mises à jour. |

L’overlay Windows de fin de fissure est **expérimental**. La lecture d’images et l’aperçu sont vérifiés. Le déclenchement et l’affichage avant la fin d’un vote réel restent à vérifier.

## Compiler

Les builds de bureau utilisent les [prérequis Tauri 2](https://v2.tauri.app/start/prerequisites/). Le client se compile depuis `tauri-desktop` avec Node.js 22 et Rust stable.

```sh
cd tauri-desktop
npm ci
npm run tauri build -- --ci --no-sign -- --locked
```

Le [projet d’origine](https://github.com/WFHelper/WFHelper) documente le client Electron et ses propres installateurs.

## Crédits et licence

- [WFHelper et ses contributeurs](https://github.com/WFHelper/WFHelper) pour le projet d’origine.
- Digital Extremes pour les données et visuels de Warframe. [WFCD](https://github.com/WFCD) et [Browse.wf](https://browse.wf) pour le catalogue, les tables publiques et les références d’images.
- [Warframe.market](https://warframe.market) pour les prix et les offres publiques.
- [Sainan/warframe-api-helper](https://github.com/Sainan/warframe-api-helper) pour le fournisseur d’instantanés utilisé par WFHelper.

Le code est sous [licence MIT](LICENSE). Les polices Barlow et Rajdhani de l’amont restent sous SIL Open Font License 1.1.
