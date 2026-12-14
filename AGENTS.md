# WFHelper Rust — règles de développement

Pour les travaux de parité, suivre le plan `docs/superpowers/plans/2026-12-12-coordination-parite.md` quand il est présent. Le fil principal attribue les fichiers et intègre les changements. Les fils Parité visuelle et Backend lui transmettent leurs résultats avant toute intégration.

Ces instructions s’appliquent à l’ensemble du dépôt, y compris aux sous-agents. La demande actuelle de l’utilisateur fixe le périmètre et les écarts voulus. Pour toute modification visuelle, lire et appliquer `docs/parite-visuelle.md`. Si les guides manquent sur la branche, appliquer les règles ci-dessous et comparer Electron et Rust sur les mêmes données, dimensions, filtres et interactions, y compris le défilement et les états vides.

## Démarrage rapide pour Luna et les autres agents

1. Identifier le résultat demandé et le moyen de l’observer. Une question sur le comportement appelle d’abord une explication. Une demande de correction inclut le raccordement complet jusqu’à la vue utilisée.
2. Depuis le worktree de mission, relever l’état initial avec les commandes suivantes. Vérifier les fichiers non suivis, dont les scripts locaux qui ne figurent pas dans un diff ordinaire.

   ```powershell
   git rev-parse --show-toplevel HEAD
   git status --short --branch
   git diff --stat
   git diff --cached --stat
   ```

3. Comparer ce relevé au mandat reçu. Les plans datés indiquent leur point de départ. Le candidat actuel peut avoir changé de branche et inclure du travail non committé. Si la cible reste ambiguë, poursuivre les lectures indépendantes et signaler précisément les candidats en conflit avant d’écrire.
4. Repérer un parcours équivalent déjà livré. Utiliser Graphify pour localiser les dépendances quand il est disponible. Comparer la révision indexée au HEAD local et vérifier les appels avec `rg` dans les fichiers de travail, y compris les modifications locales.

## Identifier le bon code

- Le README peut annoncer une version publiée différente des sources de la branche. Pour reproduire une version, comparer le tag `rust-vX.Y.Z`, le SHA et les versions dans `tauri-desktop/package.json`, `tauri-desktop/src-tauri/Cargo.toml` et `tauri-desktop/src-tauri/tauri.conf.json`. Le script compile les sources du worktree courant.

- Relever la racine Git, la branche, le commit et les modifications locales. Identifier la branche de mission et la révision Electron de comparaison. Si deux copies portent le même nom, vérifier leurs fichiers et leurs remotes.
- La référence Electron se trouve dans `src/`. Le produit Rust utilise Svelte 5 dans `tauri-desktop/src/`, Tauri 2 dans `tauri-desktop/src-tauri/` et le cœur Rust dans `rust-desktop/`. Les captures et demandes explicites de l’utilisateur précisent la version ou le comportement visé.
- Préserver les travaux en cours. Utiliser un worktree distinct si deux lots doivent toucher les mêmes fichiers. Répartir les travaux parallèles par parcours ou par fichier et confier l’intégration du build final à un seul agent.

### Où chercher en premier

| Besoin | Parcours à suivre depuis la racine Rust |
| --- | --- |
| Navigation ou interface | Partir de `tauri-desktop/src/App.svelte`, suivre le composant importé, ses styles et ses préférences. Comparer à `src/views/`, `src/components/`, `src/stores/` et `src/styles/` côté Electron. |
| Commande Tauri | Chercher le nom appelé par `invoke`, son enregistrement dans `tauri-desktop/src-tauri/src/main.rs`, puis sa fonction et sa structure Serde. Vérifier les noms de champs, les valeurs facultatives et les erreurs des deux côtés. |
| Inventaire | Dans `tauri-desktop/src-tauri/src/`, suivre `inventory_source.rs`, `inventory_follow.rs` s’il existe, et la vue concernée. Distinguer la production du fichier, sa lecture et l’actualisation de l’écran. |
| Prix et reliques | Suivre `market_view.rs`, `relic_picker.rs` et `rust-desktop/src/relics.rs`. Vérifier l’identifiant, le rang ou raffinement, le nombre de joueurs et la date du prix avant de comparer deux valeurs. |
| Overlay Windows | Partir de `RewardCapture.svelte` ou `App.svelte`, puis suivre `overlay_view.rs` pour la commande manuelle et `reward_live.rs` pour la mission. Le rendu natif est dans `rust-desktop/src/overlay.rs` et `rust-desktop/src/overlay/rewards.rs`. |

### Travail partagé

- À la délégation, préciser le worktree, la branche, le SHA de départ, les fichiers attribués, le résultat observable et les actions réservées au coordinateur. Un seul agent modifie à la fois un fichier commun tel que `App.svelte`, `main.rs` ou un fichier de verrouillage.
- Si un fichier a changé depuis sa lecture, relire le diff avant de poursuivre. Ne pas écraser le fichier entier pour résoudre un conflit. Éviter les reformatages du dépôt entier, les renommages annexes et les changements de dépendances sans rapport.
- Un sous-agent rend au coordinateur le diff ou le commit, les commandes réellement exécutées, leurs résultats et les limites. Sauf délégation explicite, le coordinateur lance la fenêtre utilisateur et publie le candidat. Une modification locale reste invisible aux autres worktrees tant qu’elle n’y a pas été intégrée.

## Livrer un parcours complet

1. Partir de l’action de l’utilisateur dans l’application. Retrouver la vue Electron, le composant partagé, la source des données et, s’il existe, le scénario de test correspondant. Repérer ensuite leurs équivalents Rust.
2. Réutiliser les composants de présentation, styles, ressources et règles de calcul déjà disponibles, en respectant les licences et mentions d’origine. Adapter l’accès aux données avec les commandes Tauri existantes. Justifier toute dépendance supplémentaire par le problème précis qu’elle résout.
3. En mode parité, reproduire le visuel **et** l’interaction observés. Un thème propre, un autre classement ou une action supplémentaire constituent des écarts. Une variante validée par l’utilisateur s’applique au périmètre demandé.
4. Utiliser les identifiants canoniques des objets et les sources prévues, dont le cache de prix configuré pour le parcours. Distinguer une quantité nulle d’une quantité inconnue et un relevé périmé d’un relevé frais. Préserver les préférences et la compatibilité des données existantes.
5. Pour garder l’application légère, réutiliser le moteur Tauri et charger les détails coûteux à l’ouverture. Si un gain de mémoire, de poids ou de temps est annoncé, le mesurer sur le même scénario, avec la même unité et le même type de build.

### Pièges récurrents

- Pour un bug, isoler la première étape où le résultat observé diverge de l’attendu. Corriger la cause commune. Pour l’OCR, examiner le signal, le cadrage, le texte et la correspondance au catalogue avant d’ajouter une règle. Une carte ambiguë garde son emplacement vide.
- Pour un overlay, préserver le focus du jeu et le passage des clics. Vérifier la libération des raccourcis et minuteries au masquage, au remplacement du panneau et à la fermeture. Inclure l’annulation, la réouverture et le retour après Alt+Tab dans la recette concernée.
- Pour une source absente, périmée ou partiellement écrite, conserver le dernier relevé valide avec sa date. Ne pas afficher un stock vide ou un prix nul par défaut. Ne pas envoyer de données joueur au service de prix.
- Avant de modifier une structure partagée, chercher aussi ses constructions, comparaisons, sérialisations et usages sous `#[cfg(windows)]`. Une compilation du cœur seul peut ignorer une rupture dans le consommateur Tauri.

## Compiler sous Windows sur ce poste

Depuis la racine du worktree Rust, lancer `pwsh -NoProfile -File .\build-windows.ps1`. Le script reconstruit Svelte puis Tauri en mode release avec les ressources intégrées. Il suppose les dépendances du frontend déjà installées et affiche le chemin du binaire en cas de succès.

- Cargo et Rustup se trouvent sous `D:\Applications\Rust` dans `cargo\bin` et `rustup`. La cible est `x86_64-pc-windows-gnu`.
- Si `dlltool.exe`, `gcc.exe` ou `windres.exe` manque dans le terminal, utiliser le script. Il ajoute temporairement `D:\Documents\2026-11-06\tu-x20\work\tauri-binutils\mingw64\bin` au PATH. Le paramètre `-MinGWBin` permet de changer ce chemin.
- Le cache partagé est `D:\Temp\wfhelper-parity-package-target`. Pour compiler en parallèle, utiliser un dossier distinct via `-TargetDir` et un worktree distinct pour éviter deux écritures dans le même `dist/`.
- Avec `-Portable`, le script copie ensemble `wfhelper-tauri.exe` et `WebView2Loader.dll` dans un dossier unique à côté de `release`. Conserver ces deux fichiers ensemble pour ouvrir la fenêtre.

### Préparer une démonstration

```powershell
pwsh -NoProfile -File .\build-windows.ps1 -Portable
if ($LASTEXITCODE -ne 0) { throw 'Compilation interrompue' }
Get-Process -Name wfhelper-tauri -ErrorAction SilentlyContinue |
    Select-Object Id, Path, MainWindowTitle, Responding
```

- Si les dépendances manquent sur une copie neuve, exécuter `npm.cmd ci` dans `tauri-desktop/` avec son `package-lock.json`. Ne pas mélanger avec les dépendances Electron à la racine. En cas d’échec, lire la première erreur et vérifier les chemins affichés avant de réinstaller un outil ou de modifier Windows.
- Utiliser le chemin imprimé par cette exécution. Ne jamais présenter un ancien exe resté dans `release/` comme le résultat d’une compilation échouée. Vérifier la présence de la DLL avant de fermer une version fonctionnelle.
- Pour un remplacement demandé, cibler l’ancien processus par chemin et PID, demander sa fermeture normale et attendre sa sortie. Ne jamais arrêter tous les processus par nom. Si la fenêtre ne se ferme pas, examiner son état avant de lancer une seconde instance.
- Après lancement, contrôler le chemin du processus, le titre et le contenu de la fenêtre. Un PID seul peut correspondre à un dialogue d’erreur. Le numéro de version peut être identique entre deux builds. Pour une démonstration, ouvrir la vue demandée et distinguer l’aperçu local du déclenchement en mission.

## Vérifier et livrer

### Messages de commit

- **72 caractères maximum pour le titre complet**, préfixe `type(scope): `, espaces et ponctuation compris. Écrire une seule ligne en français, à l’impératif, sans corps de message.
- Avant de créer le commit, compter les caractères du titre final et le raccourcir si nécessaire. Exemple conforme à `scripts/check-commit-msg.mjs` — `feat(reliques): ajoute le défilement au clavier`.

### Contrôles et publication

Regrouper les changements en préversions thématiques substantielles. Réserver la 1.0 à une application suffisamment complète et stable pour une diffusion large. Les candidats de test restent distincts des publications.

- Choisir les tests selon le risque. Une modification de mise en page exige une comparaison du rendu. Une modification du calcul de stock exige une assertion sur les quantités. Une modification d’un sélecteur de recette doit toujours vérifier le résultat visible qu’il protégeait.
- Depuis `tauri-desktop/`, `npm run build` construit le frontend et `node --test src/worldLayout.test.js` illustre une vérification métier ciblée. Les commandes de test Rust et de fabrication des paquets font référence aux [recettes Windows](.github/workflows/tauri-windows.yml) et [Linux](.github/workflows/tauri-linux.yml). Pour Electron, suivre [VERIFICATION.md](VERIFICATION.md).
- Vérifier le build réellement lancé, par le chemin de son exécutable et par un élément visible propre à la modification. Tester dans un profil de recette isolé lorsque l’action change des objectifs, des préférences ou un inventaire. Une demande de démonstration appelle une seule fenêtre du compagnon. Préserver le jeu et les autres tâches en cours.
- Regrouper les changements en lots cohérents. Avant un commit, contrôler les fichiers inclus. Garder hors de Git les captures de session, inventaires personnels, profils, journaux privés et secrets. Un push de test cible la branche convenue. La publication d’une release nécessite une demande explicite et inclut la mise à jour du README de `main`.
- Au bilan, indiquer ce qui est modifié, où la version est disponible, les contrôles effectivement exécutés et les écarts ouverts. Rattacher les résultats de CI au SHA testé. Un pourcentage de parité doit indiquer son périmètre, son dénominateur et les cas encore non vérifiés.
- Relire `git diff --check`, le diff des fichiers concernés et `git status --short`. Vérifier séparément les nouveaux fichiers et l’index. Pour un commit, sélectionner explicitement les chemins ou les portions du lot. Ne pas inclure les travaux d’un autre agent par accident.
- Décrire chaque preuve selon sa portée. Une maquette illustre une intention, une capture montre une version lancée, une simulation exerce des données contrôlées et une mission réelle vérifie le déclenchement en jeu. Ne pas annoncer une validation Linux sur la seule base du build Windows.
- Pour une pré-release autorisée, synchroniser README de `main`, changelog et notes avec les fonctions effectivement livrées. Vérifier le commit ciblé, les résultats Windows et Linux et les fichiers distribués. Distinguer branche poussée, tag créé et pré-release accessible.
