# WFHelper Rust

Compagnon Warframe non officiel pour Windows et Linux. Ce fork de [WFHelper 2.1.1](https://github.com/WFHelper/WFHelper/tree/v2.1.1) porte l’interface vers **Tauri 2 et Svelte**, avec les modèles et les accès aux données en Rust.

## Installation

Téléchargez le paquet 0.1.1 qui correspond à votre système dans les [Releases de Kêpos Labs](https://github.com/kepos-labs/wfhelper-rust/releases/tag/rust-v0.1.1).

- **Windows x64** utilise l’installateur `WFHelper-Rust-0.1.1-windows-x64-setup.exe` et WebView2. L’installateur est non signé.
- **Linux x64** utilise le paquet `.deb` ou l’AppImage. Les deux formats sont testés sous Ubuntu 22.04.

La branche `main` est la référence de WFHelper Rust. Les changements de parité sont intégrés dans `rust/next-parity` avant validation. Les tags `rust-v*` identifient les versions Rust publiées.

Sur Windows x64, **Réglages → À propos** permet de vérifier manuellement si Kêpos Labs a publié un installateur plus récent. La vérification affiche le résultat et laisse le téléchargement à l’utilisateur.

### Données d’inventaire

Warframe ne fournit pas d’API locale d’inventaire. Au premier lancement d’un build de la branche Rust actuelle, l’assistant propose ces choix.

- **warframe-api-helper**, sous Windows. WFHelper Rust suit le fichier local `inventory.json` généré par le helper de Sainan pendant le jeu. Le helper est un programme séparé qui lit la mémoire du jeu. Le bouton ouvre sa page officielle pour une installation manuelle.
- **Importer un JSON**. Sélectionnez un instantané d’inventaire compatible déjà disponible sur votre appareil.
- **Importer le cache AlecaFrame**. Sélectionnez le fichier local `lastData.dat`. WFHelper Rust suit les mises à jour du fichier et conserve le dernier inventaire valide si une réécriture est incomplète.
- **Continuer sans inventaire**. Le Monde et les offres publiques du Marché restent accessibles. Les quantités possédées et les calculs de stock dans Reliques, Fonderie et Maîtrise nécessitent un inventaire.

L’assistant reste accessible depuis **Réglages → Source d’inventaire**. Cette section indique l’état de la source et la date du dernier instantané accepté. Les imports JSON et AlecaFrame lisent le fichier choisi. Les overlays Windows utilisent des données publiques ou une capture d’écran.

Le téléchargement automatique du helper et la collecte en direct sous Linux restent à intégrer.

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
