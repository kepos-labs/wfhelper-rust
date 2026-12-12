# Résilience aux mises à jour de Warframe

Priorité aux lots 3 à 9 du plan de résilience, en complément de la parité avec Electron 06fa6897. Le candidat de départ aa025b5b utilise le générateur 2. Garder la route de prix indépendante. Ne publier ni tag ni release pendant les essais.

| Lot | Vérifications locales | Critères encore ouverts |
| --- | --- | --- |
| 3 · Équipements | Le générateur 3 projette 800 identifiants WFCD, 162 sets Prime, 14 sets supplémentaires et 3 371 associations Fonderie avec WFCD 1.1276.57 et PEP 0.6.14. Conserver les règles spéciales Electron, les ensembles corrigés et les imports manuels. | Tester une rotation à chaud puis le redémarrage, les fiches détaillées des composants et les totaux sur les paquets. |
| 4 · Images et butin | 11 355 correspondances de fichiers. Utiliser une version numérique WFCD validée et un nom de fichier filtré. | Vérifier les images réellement affichées, le cache hors connexion et la mise à jour des tables de butin. |
| 5 · Monde et Syndicats | 132 packs de Résurgence Prime. Le repli par identifiant conserve les packs vérifiés absents de la source. | Valider une visite Varzia, les mises à prix, les 17 syndicats et les réserves partagées. Rejouer le stock Baro après passage de deux à zéro. |
| 6 · OCR | Le lecteur du journal teste initialisation, récompenses et fermeture avec et sans extension de script, y compris les faux positifs de conversation. | Rejouer les captures FR et EN, mesurer les titres et les emplacements, confirmer séparément en jeu. |
| 7 · Audit | Le générateur vérifie les changements d’identifiants, les références et les pertes de traductions, y compris à volume stable. | Contrôler le journal sur une mise à jour réelle, définir la remontée des alertes privées. |
| 8 · Repli | Cache atomique, récupération de la génération précédente après corruption et rejet des retours en arrière. | Manifeste signé, gestion des clés et révocation, test de rotation et vérification des anciens clients. |
| 9 · Simulation | Profil Windows isolé, sans réseau, équipement fictif ajouté au catalogue après compilation. Le client retrouve le nom français du schéma, la catégorie, un set complet avec deux exemplaires du même composant et 3 000 XP restants au rang maximal 30. | Étendre au butin, à la recherche, aux nouvelles reliques et aux paquets Linux. |

Les contrôles locaux du générateur s’exécutent depuis backend/catalog-vps avec `python -B -m unittest -v`. Pour une génération à blanc, définir CATALOG_STATE sur un répertoire de test isolé avant `python -B catalog.py refresh`. Ne jamais placer un catalogue synthétique dans l’état du service public.
