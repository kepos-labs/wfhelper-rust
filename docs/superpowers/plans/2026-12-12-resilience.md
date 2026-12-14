# 0.1.6 — Résilience aux mises à jour de Warframe

Terminer les vérifications autonomes des lots 3 à 9, dont les paquets Windows NSIS et Linux DEB/AppImage sur le même SHA, les migrations depuis 0.1.5 et le fonctionnement hors connexion. Le seul test demandé au joueur pour la 0.1.6 est une fissure en escouade. Vérifier le déclenchement automatique de l’OCR, la lecture des titres, le placement de chaque bloc et la fermeture du panneau. Les écarts restants continuent d’être suivis séparément. Le jalon de fiabilité des données et des choix passe en [0.1.7](2026-12-12-coordination-parite.md).

| Lot | Vérifications locales | Critères encore ouverts |
| --- | --- | --- |
| 3 · Équipements | Le générateur 3 projette 800 identifiants WFCD, 162 sets Prime, 14 sets supplémentaires et 3 371 associations Fonderie avec WFCD 1.1276.57 et PEP 0.6.14. Conserver les règles spéciales Electron, les ensembles corrigés et les imports manuels. | Tester une rotation à chaud puis le redémarrage, les fiches détaillées des composants et les totaux sur les paquets. |
| 4 · Images et butin | 11 355 correspondances de fichiers. Le Wiki retrouve le laboratoire du châssis Yareli en ligne puis hors connexion. | Vérifier le rendu des images et le renouvellement des tables sur les paquets. |
| 5 · Monde et Syndicats | 132 packs Varzia, 81 tables de mises à prix, 145 objectifs et 17 syndicats dans la génération 4. Baro suit le passage de deux à zéro à 650 et 1 200 px utiles. | Valider une visite Varzia, les mises à prix et les réserves partagées sur les paquets. |
| 6 · OCR | Catalogue signé de génération 4, essais Windows sur 31 captures dont 8 négatives. 72 récompenses sur 72 dans la bonne colonne et aucun faux positif. Six formats de 1 280 × 720 à 3 440 × 1 440 avec 24 centres de cartes contrôlés. Rejeux publics Electron et synthétiques FR et EN réussis. | Confirmer en jeu le déclenchement, la position des blocs et la fermeture sur le candidat final. |
| 7 · Audit | Sur le VPS, la suppression d’une traduction française à volume constant a bloqué une génération isolée. L’alerte privée de priorité erreur a été vérifiée sur un échec et son absence sur une réussite. | Observer la prochaine modification réelle des sources. Le dernier contrôle en production indique des données inchangées. |
| 8 · Repli | Signature Ed25519 vérifiée par Windows en ligne puis hors connexion. Une signature altérée déclenche une nouvelle récupération. En tests isolés, la rotation renouvelle l’ETag à sources constantes et Rust refuse les clés inconnues ou retirées, sur le réseau et sur disque. | Vérifier la migration avec les anciens paquets. Le premier chargement après migration du cache non signé nécessite une connexion. |
| 9 · Simulation | Profil Windows isolé, sans réseau, équipement fictif ajouté au catalogue après compilation. Le client retrouve le nom français du schéma, la catégorie, un set complet avec deux exemplaires du même composant et 3 000 XP restants au rang maximal 30. | Étendre au butin, à la recherche, aux nouvelles reliques et aux paquets Linux. |

## Recette du 12 décembre

Sur le code applicatif bfa56083, les cinq rejeux OCR Windows passent avec le catalogue signé. Le planificateur retrouve Axi C13 par Voruna et Caliban Prime Neuroptics hors connexion avec et sans inventaire. Les quatre raffinements sont absents de WFCD 1.1276.6 et présents dans la version 1.1276.57 du relevé. Ces essais ne nécessitent aucune clé supplémentaire dans les paquets.

Mesures Windows GNU optimisées sur trois lancements alternés par version, avec le même inventaire fictif, des profils neufs et une fenêtre à la fois. La mémoire privée inclut WebView2 et ses processus. La durée d’ouverture inclut la connexion de l’outil de mesure à WebView2. Les médianes ne prédisent pas les performances sur un inventaire réel.

| Version | Exécutable en octets | Ouverture | Au repos | Maîtrise | Inventaire |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0.1.5 | 48 174 080 | 620 ms | 256,9 Mio | 292,9 Mio | 303,3 Mio |
| 0.1.6 bfa56083 | 51 443 200 | 658 ms | 297,7 Mio | 339,3 Mio | 346,7 Mio |

- Lots 3 et 5. Sous Windows, à 950 et 1 500 px de fenêtre, sans inventaire ni actualisation manuelle, les trois caveaux Entrati affichent 14, 16 et 15 probabilités. Le relevé du test passe de 573 à 618 lignes de butin. Les deux contrats Narmer restent sans détail. Les valeurs dépendent de la rotation et ne constituent pas des seuils fixes.
- Lot 4. Les trois packs Varzia avec équipements affichent 3, 6 et 3 miniatures sans débordement. Quatre illustrations de packs sur cinq répondent HTTP 404 chez Browse.wf. Les miniatures représentent les équipements et ne remplacent pas les illustrations absentes des accessoires.
- Lot 8. Les lecteurs extraits de aa025b5b et a8ce0440 ont accepté le même JSON public que 4a5cee83, puis une réponse 304 et une réouverture hors ligne. Le lecteur signé a refusé le cache historique avant de le remplacer en ligne. Ces essais de modules ne couvrent pas les installateurs.
- Lot 9. Après remplacement du cache par HTTP local et relecture hors ligne, une nouvelle relique synthétique conserve son identifiant de récompense, son nom français, sa rareté, ses ducats et sa probabilité. Sans inventaire, la possession reste inconnue. Une nouvelle signature ou une modification des seules reliques ne déclenche pas la demande de redémarrage. Un changement du graphe des équipements la déclenche.

Depuis backend/catalog-vps, lancer `python -B -m unittest -v`. Pour une génération isolée, définir CATALOG_STATE, CATALOG_KEY et CATALOG_KEY_ID avec un répertoire et une clé de test. Garder les données synthétiques hors du service public.
