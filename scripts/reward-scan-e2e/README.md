# Recette OCR des récompenses

Sous Windows, utiliser PowerShell 7, les moteurs OCR Windows français et anglais et la chaîne de compilation Tauri du projet. Construire le frontend au préalable. Utiliser un instantané JSON du catalogue public déjà vérifié, avec les traductions, les objets et les reliques. Aucun inventaire joueur ni lancement du jeu n’est nécessaire.

Depuis la racine du dépôt, adapter les chemins locaux puis exécuter

```powershell
./scripts/reward-scan-e2e/test-reward-matrix.ps1 -Catalog D:/Temp/catalog/public.json -OutDir D:/Temp/recette-ocr
```

Le script crée un dossier par exécution. Il vérifie les identifiants des titres des deux langues, la lecture de captures publiques, un écran vide et les deux lots suivants.

- **Catalog** dessine chaque récompense dans chaque langue à 1920 × 1080. Il complète le dernier groupe de quatre avec les premiers titres. Si une traduction française manque, le rapport compte séparément les variantes de secours formées avec le nom Prime et le type de pièce. Elles ne prouvent pas le libellé utilisé en jeu. Le test échoue si aucun libellé ne correspond à l’identifiant.
- **Matrix** garde quatre titres par langue pour isoler les changements de géométrie. Il croise les hauteurs 720, 1080, 1440 et 2160 avec les ratios 16:9, 16:10, 21:9 et 32:9 et les escouades de un à quatre. Il ajoute les échelles 80 % et 90 % en 2560 × 1440. Les contrôles portent sur le nombre de cartes, les identifiants dans l’ordre attendu, les centres et la position calculée sous les cartes.

Pour rejouer des captures, passer aussi `-Replay @('D:/Temp/corpus/manifest.json')`. Utiliser le format du [manifeste public](fixtures/public/live-rust-manifest.json). Une case inconnue vaut `null`, un écran sans récompense attend `[]`. Conserver hors dépôt les images et les journaux de session. Une erreur de lecture ou un écart fait échouer la commande. Consulter les journaux dans le dossier indiqué à la fin.

Les tests synthétiques utilisent un fond contrôlé. Une validation en jeu reste nécessaire pour le déclenchement, la visibilité effective et la fermeture du panneau. Sur les images réduites sous 720p, certaines lettres peuvent être indéchiffrables. Garder la case vide si le titre ne permet pas de trancher.
