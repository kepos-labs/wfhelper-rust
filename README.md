# WFHelper Rust

Compagnon Warframe non officiel pour Windows et Linux. Ce fork de [WFHelper 2.1.1](https://github.com/WFHelper/WFHelper/tree/v2.1.1) porte l’interface vers **Tauri 2 et Svelte**, avec les modèles et les accès aux données en Rust.

## Pré-release 0.1.7 · Inventaire, valorisation et confort

La [pré-release 0.1.7](https://github.com/kepos-labs/wfhelper-rust/releases/tag/rust-v0.1.7) améliore la fraîcheur de l’inventaire, mémorise les préférences d’affichage et harmonise la valorisation entre l’Inventaire, le Tableau de bord et les Reliques. Consultez les [notes de pré-release](docs/versions/0.1.7.md) et le [journal des changements](CHANGELOG.md).

## Installation

Téléchargez la pré-release pour votre système. Vérifiez le paquet avec le fichier `SHA256SUMS.txt` joint à la pré-release.

- **Windows x64** utilise [l’installateur 0.1.7](https://github.com/kepos-labs/wfhelper-rust/releases/download/rust-v0.1.7/WFHelper-Rust-0.1.7-windows-x64-setup.exe) et WebView2. L’installateur est non signé.
- **Linux x64** utilise le [paquet DEB 0.1.7](https://github.com/kepos-labs/wfhelper-rust/releases/download/rust-v0.1.7/WFHelper-Rust-0.1.7-linux-amd64.deb) ou l’[AppImage 0.1.7](https://github.com/kepos-labs/wfhelper-rust/releases/download/rust-v0.1.7/WFHelper-Rust-0.1.7-linux-amd64.AppImage). Les deux formats sont testés sous Ubuntu 22.04.

La branche `main` est la référence de WFHelper Rust. Les candidats sont testés sur `rust/test-electron-reuse`. Les tags `rust-v*` identifient les versions Rust publiées.

Dans **Réglages → À propos**, vous pouvez rechercher manuellement une nouvelle version pour votre format de paquet. L’application vous indique le résultat et vous laisse lancer le téléchargement.

### Données d’inventaire

Warframe ne fournit pas d’API locale d’inventaire. Au premier lancement, l’assistant permet de régler l’apparence et la taille du texte, puis de choisir la source du stock.

- **warframe-api-helper**, sous Windows x64. Choisissez **Télécharger le helper** dans l’assistant. WFHelper Rust télécharge l’exécutable officiel 1.1.2 de Sainan et vérifie son empreinte SHA-256 avant de l’enregistrer. Ouvrez ensuite son dossier, lancez le helper pendant que Warframe est ouvert, puis choisissez **Suivre l’instantané**. Le helper lit la mémoire du jeu et produit un `inventory.json` par lancement. En mode suivi, WFHelper Rust consulte l’export le plus récent dans le dossier du helper Rust ou dans celui de WFHelper Electron. Le lien vers les versions officielles reste disponible.
- **Importer un JSON**. Sélectionnez un instantané d’inventaire compatible déjà disponible sur votre appareil.
- **Importer le cache AlecaFrame**. Sélectionnez le fichier local `lastData.dat`. WFHelper Rust suit les mises à jour du fichier et conserve le dernier inventaire valide si une réécriture est incomplète.
- **Continuer sans inventaire**. Le Monde et les offres publiques du Marché restent accessibles. Les quantités possédées et les calculs de stock dans Reliques, Fonderie et Maîtrise nécessitent un inventaire.

L’assistant reste accessible depuis **Réglages → Inventaire → Source d’inventaire**. Cette section indique l’état de la source et la date du dernier instantané accepté. Les imports JSON et AlecaFrame lisent le fichier choisi. Les overlays Windows utilisent des données publiques ou une capture d’écran.

La connexion au jeu et la fin d’une mission déclenchent une relecture de l’export local du helper. Pour créer un nouveau relevé, relancez le helper. Le suivi conserve le dernier relevé valide quand une écriture est incomplète.

Sous Linux, les imports JSON et AlecaFrame permettent de connecter l’inventaire. La collecte directe depuis le jeu reste à intégrer.

### Scans du Codex

Dans **Maîtrise → Codex → Sources et profil du Codex**, ouvrez **Actualisation manuelle depuis Warframe**. Si l’inventaire indique le compte ou si WFHelper a écrit une liaison correspondant à l’instantané, **Consulter le profil associé à l’inventaire** utilise ce compte. Vous pouvez aussi saisir directement l’identifiant de votre profil Warframe.

Dans **Réglages du profil Codex**, enregistrez l’identifiant à utiliser pour vos scans. Ce choix local reste actif après redémarrage et après une mise à jour de l’inventaire. Si vous changez de compte, choisissez **Changer de profil** ou **Retirer le profil enregistré** pour revenir au profil proposé par l’inventaire.

Pour un instantané JSON sans identifiant de compte, consultez votre profil, puis choisissez **Associer ce profil à l’inventaire**. Cette association vaut pour le contenu exact de l’instantané. Si Sainan écrit une nouvelle version dépourvue d’identifiant ou de fichier de liaison, confirmez l’association de nouveau.

Un producteur d’instantanés compatible peut écrire `inventory.profile.json` à côté de l’inventaire suivi automatiquement. Ce fichier JSON contient `accountId` et `hash`, le SHA-256 en minuscules des octets exacts de `inventory.json`. Le producteur doit écrire les fichiers par remplacement atomique et ne publier la liaison qu’après une collecte réussie. WFHelper Rust ignore une liaison qui ne correspond pas à l’instantané chargé.

Le relevé d’un profil associé peut être rouvert hors ligne après redémarrage. Le Codex indique alors **Copie locale** et la date du relevé. **Revenir à l’inventaire** efface cette copie.

## Fonctionnalités et parité

La pré-release reprend les parcours de WFHelper Electron 2.1.1. La colonne « Écart principal » signale ce qui reste à couvrir. Le relevé par vue distingue les comparaisons visuelles, les scénarios empaquetés et les essais en jeu. [Plan et preuves de la 0.1.7](https://github.com/kepos-labs/wfhelper-rust/blob/3fb8245d55a8a6691517f5ab8a232ffa76abda91/docs/superpowers/plans/2026-12-14-inventaire-valorisation.md)

| Catégorie | Disponible dans la préversion | Écart principal |
|---|---|---|
| Tableau de bord | Cycles, fissures, Baro, Fonderie, historiques, valeur de stock en cache et objectifs de Maîtrise. | Options et détachement par widget. Les alertes reposent sur les offres observées dans l’application. |
| Inventaire | Recherche, liste et cartes, favoris partagés avec le Marché, cotations des mods et Arcanes par rang, ducats, éclats d’Archonte par Warframe, fiches et sources Wiki. Les ensembles complets sont évalués séparément de leurs pièces. | Certaines catégories et fiches restent différentes de la référence Electron. |
| Fonderie | Recettes, réservation des composants déjà fabriqués, composants imbriqués, fabrications en cours, objectifs et liste à récolter. | Couverture des recettes et cas particuliers. |
| Maîtrise | Collection en cartes, progression, fiches des ensembles échangeables, feuille de route avec coût des prérequis, objectifs avec sous-recettes et couverture des besoins communs, Codex et Incarnon. | La présentation des cartes d’objectif et de la feuille de route diffère encore. L’inventaire Sainan seul ne signale pas les changements de compte. |
| Statistiques | Grille de graphiques, choix des périodes et ressources, soldes, variations et export. | Collecte en conditions réelles et validation des changements de jour. |
| Monde | Cycles avec une cloche par ligne et un délai indépendant de 0 à 120 minutes, fissures, Arbitrages, primes, Circuit, Baro et Varzia. Sections rétractables, fenêtres détachables et historique local. | La couverture des données publiques dépend des rotations et des tables disponibles. |
| Syndicats | Cartes de réputation, 17 factions, pools, objectifs, sacrifices et arbre de fabrication avec récapitulatif des coûts et des manques. Fiches Wiki et historique Baro. | Le classement des schémas et certains contrôles de l’arbre diffèrent encore. L’historique d’une offre dépend d’une référence confirmée. |
| Marché | Recherche, carnet d’offres publiques filtrable, prix unitaires et par lot, fiches, favoris, seuils locaux, chandeliers et canal de Donchian. | Parcours connectés et surveillance continue des alertes. |
| Analyse des échanges | Registre local, graphiques et indicateurs FIFO, imports, corrections et exports CSV/JSON. | Rapprochement et comparaison sur un historique réel. |
| Reliques | Planificateur, raffinements, chances en escouade, valeurs estimées, sources et aperçu. | Couverture des cotations et validation de l’overlay pendant un vote réel. |
| Wiki | Recherche par objet, lieu ou ennemi, avec liens contextuels. | Couverture des sources d’acquisition. |
| Rivens | Cartes complètes ou compactes, défis des Rivens voilés, notation, simulation de rang et offres publiques. | Historique des relances et scan en overlay. |
| Analyse de partie | Tableau récapitulatif des Arbitrages, Profit-Taker, comparaisons, notes et suivi de fichiers. | Suivi en direct et rejeu complet sur des sessions réelles. |
| Missions | Dernier relevé avec récompenses, historique filtrable, rejeu, archivage des fins datées d’un journal choisi et liens Wiki. | Collecte automatique des nouvelles récompenses en jeu. |
| Réglages | Rubriques persistantes, source d’inventaire, thèmes, échelle, barre latérale, overlays et recherche manuelle de mise à jour. | Démarrage avec le jeu et installation automatique des mises à jour. |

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
