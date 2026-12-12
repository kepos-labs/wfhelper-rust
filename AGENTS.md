# WFHelper Rust — règles de développement

Pour les travaux de parité, suivre le [plan de coordination des trois fils](docs/superpowers/plans/2026-12-12-coordination-parite.md). Le fil principal attribue les fichiers et intègre les changements. Les fils Parité visuelle et Backend lui transmettent leurs résultats avant toute intégration.

Ces instructions s’appliquent à l’ensemble du dépôt, y compris aux sous-agents. La demande actuelle de l’utilisateur fixe le périmètre et les écarts voulus. Pour toute modification visuelle, lire et appliquer la [méthode de parité Electron → Tauri](docs/parite-visuelle.md) avant de modifier le rendu.

## Identifier le bon code

- Relever la racine Git, la branche, le commit et les modifications locales. Identifier la branche de mission et la révision Electron de comparaison. Si deux copies portent le même nom, vérifier leurs fichiers et leurs remotes.
- La référence Electron se trouve dans `src/`. Le produit Rust utilise Svelte 5 dans `tauri-desktop/src/`, Tauri 2 dans `tauri-desktop/src-tauri/` et le cœur Rust dans `rust-desktop/`. Les captures et demandes explicites de l’utilisateur précisent la version ou le comportement visé.
- Préserver les travaux en cours. Utiliser un worktree distinct si deux lots doivent toucher les mêmes fichiers. Répartir les travaux parallèles par parcours ou par fichier et confier l’intégration du build final à un seul agent.

## Livrer un parcours complet

1. Partir de l’action de l’utilisateur dans l’application. Retrouver la vue Electron, le composant partagé, la source des données et, s’il existe, le scénario de test correspondant. Repérer ensuite leurs équivalents Rust.
2. Réutiliser les composants de présentation, styles, ressources et règles de calcul déjà disponibles, en respectant les licences et mentions d’origine. Adapter l’accès aux données avec les commandes Tauri existantes. Justifier toute dépendance supplémentaire par le problème précis qu’elle résout.
3. En mode parité, reproduire le visuel **et** l’interaction observés. Un thème propre, un autre classement ou une action supplémentaire constituent des écarts. Une variante validée par l’utilisateur s’applique au périmètre demandé.
4. Utiliser les identifiants canoniques des objets et les sources prévues, dont le cache de prix configuré pour le parcours. Distinguer une quantité nulle d’une quantité inconnue et un relevé périmé d’un relevé frais. Préserver les préférences et la compatibilité des données existantes.
5. Pour garder l’application légère, réutiliser le moteur Tauri et charger les détails coûteux à l’ouverture. Si un gain de mémoire, de poids ou de temps est annoncé, le mesurer sur le même scénario, avec la même unité et le même type de build.

## Vérifier et livrer

Regrouper les changements en préversions thématiques substantielles. Réserver la 1.0 à une application suffisamment complète et stable pour une diffusion large. Les candidats de test restent distincts des publications.

- Choisir les tests selon le risque. Une modification de mise en page exige une comparaison du rendu. Une modification du calcul de stock exige une assertion sur les quantités. Une modification d’un sélecteur de recette doit toujours vérifier le résultat visible qu’il protégeait.
- Depuis `tauri-desktop/`, `npm run build` construit le frontend et `node --test src/worldLayout.test.js` illustre une vérification métier ciblée. Les commandes de test Rust et de fabrication des paquets font référence aux [recettes Windows](.github/workflows/tauri-windows.yml) et [Linux](.github/workflows/tauri-linux.yml). Pour Electron, suivre [VERIFICATION.md](VERIFICATION.md).
- Vérifier le build réellement lancé, par le chemin de son exécutable et par un élément visible propre à la modification. Tester dans un profil de recette isolé lorsque l’action change des objectifs, des préférences ou un inventaire. Une demande de démonstration appelle une seule fenêtre du compagnon. Préserver le jeu et les autres tâches en cours.
- Regrouper les changements en lots cohérents. Avant un commit, contrôler les fichiers inclus. Garder hors de Git les captures de session, inventaires personnels, profils, journaux privés et secrets. Un push de test cible la branche convenue. La publication d’une release nécessite une demande explicite et inclut la mise à jour du README de `main`.
- Au bilan, indiquer ce qui est modifié, où la version est disponible, les contrôles effectivement exécutés et les écarts ouverts. Rattacher les résultats de CI au SHA testé. Un pourcentage de parité doit indiquer son périmètre, son dénominateur et les cas encore non vérifiés.
