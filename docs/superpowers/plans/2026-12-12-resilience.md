# 0.1.6 — Résilience aux mises à jour de Warframe

Les lots 3 à 9 conditionnent la publication. Vérifier les paquets Windows NSIS et Linux DEB/AppImage sur le même SHA, les migrations depuis 0.1.5 et le fonctionnement hors connexion. Conserver la preuve en jeu pour les overlays. Documenter les écarts et attendre leur acceptation explicite. Le jalon de fiabilité des données et des choix passe en [0.1.7](2026-12-12-coordination-parite.md).

| Lot | Vérifications locales | Critères encore ouverts |
| --- | --- | --- |
| 3 · Équipements | Le générateur 3 projette 800 identifiants WFCD, 162 sets Prime, 14 sets supplémentaires et 3 371 associations Fonderie avec WFCD 1.1276.57 et PEP 0.6.14. Conserver les règles spéciales Electron, les ensembles corrigés et les imports manuels. | Tester une rotation à chaud puis le redémarrage, les fiches détaillées des composants et les totaux sur les paquets. |
| 4 · Images et butin | 11 355 correspondances de fichiers. Le Wiki retrouve le laboratoire du châssis Yareli en ligne puis hors connexion. | Vérifier le rendu des images et le renouvellement des tables sur les paquets. |
| 5 · Monde et Syndicats | 132 packs Varzia, 81 tables de mises à prix, 145 objectifs et 17 syndicats dans la génération 4. Baro suit le passage de deux à zéro à 650 et 1 200 px utiles. | Valider une visite Varzia, les mises à prix et les réserves partagées sur les paquets. |
| 6 · OCR | Catalogue signé de génération 4, essais Windows sur 31 captures dont 8 négatives. 72 récompenses sur 72 dans la bonne colonne et aucun faux positif. Six formats de 1 280 × 720 à 3 440 × 1 440 avec 24 centres de cartes contrôlés. Rejeux publics Electron et synthétiques FR et EN réussis. | Confirmer en jeu le déclenchement, la position des blocs et la fermeture sur le candidat final. |
| 7 · Audit | Le générateur vérifie les changements d’identifiants, les références et les pertes de traductions, y compris à volume stable. | Contrôler le journal sur une mise à jour réelle, définir la remontée des alertes privées. |
| 8 · Repli | Signature Ed25519 vérifiée par Windows en ligne puis hors connexion. Une signature altérée déclenche une nouvelle récupération. | Vérifier rotation, révocation et anciens clients. Le premier chargement après migration du cache non signé nécessite une connexion. |
| 9 · Simulation | Profil Windows isolé, sans réseau, équipement fictif ajouté au catalogue après compilation. Le client retrouve le nom français du schéma, la catégorie, un set complet avec deux exemplaires du même composant et 3 000 XP restants au rang maximal 30. | Étendre au butin, à la recherche, aux nouvelles reliques et aux paquets Linux. |

Depuis backend/catalog-vps, lancer `python -B -m unittest -v`. Pour une génération isolée, définir CATALOG_STATE, CATALOG_KEY et CATALOG_KEY_ID avec un répertoire et une clé de test. Garder les données synthétiques hors du service public.
