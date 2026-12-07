# Cache de cotations WFHelper sur VPS

> Exécuter les lots dans l’ordre et consigner les preuves de fonctionnement et de mesure.

**Objectif.** Déployer un cache pilote sur un VPS Kêpos Labs et mesurer l’effet sur Maîtrise et Reliques avec le même inventaire et les mêmes cotations.

**Architecture.** WFHelper Rust possède déjà un lecteur d’instantané commun, des validations de prix et un cache disque. Le pilote récupère le flux public compatible de WFHelper, en extrait les cotations nécessaires et garde une copie persistante. Le VPS répond par HTTPS via un point de terminaison de test. L’application sélectionne explicitement ce point de terminaison pour les essais.

## Contrat et périmètre

- Conserver `version`, `generatedAt`, `prices`, `meta` et `orderSummaries` dans le contrat attendu par `market_view/snapshot.rs`. Le pilote peut rendre les deux dernières tables vides. Préserver la base `closed-volume-average-48h-v1`, la date par cotation et les statuts inconnus.
- Utiliser le flux public WFHelper avec un agent identifiable, une requête conditionnelle via ETag et un intervalle respectant la fraîcheur annoncée par l’amont. Conserver le dernier instantané valide si le serveur renvoie une erreur, un corps illisible ou une limitation. Aucune collecte par objet sur le VPS pour ce pilote.
- Garder la configuration du pilote explicite. Exposer uniquement la lecture du snapshot et son état de fraîcheur. Garder inventaires, quantités, données de compte et secrets hors du service.
- Vérifier l’usage des données avant exposition publique. Le pilote sert à mesurer le cache pour Maîtrise et Reliques. La branche de livraison conserve la source existante par défaut.

## Exécution

- [x] Mesurer la référence actuelle à partir du flux et du lecteur Rust existants. Relever taille transférée, âge des cotations, délai jusqu’au premier affichage et nombre de requêtes. Préparer un inventaire de test reproductible.
- [x] Implémenter le rafraîchissement du cache dans `backend/price-cache-vps`. Tester HTTP 200, HTTP 304, panne amont, persistance après redémarrage, vieillissement des données et limites de taille. Utiliser un fichier JSON remplacé atomiquement pour le premier pilote. Une base sera utile si une interrogation par lot ou un historique devient nécessaire.
- [x] Vérifier dans l’application installée le raccordement du fournisseur pilote au lecteur Rust, à Maîtrise et au planificateur de Reliques. Comparer les cotations à partir du même relevé de ventes clôturées. Vérifier le retour au cache local en cas de panne et le traitement des ETags par source.
- [x] Confirmer l’accès SSH à un VPS existant et réservé pour ce pilote, sa marge CPU/RAM/disque, le runtime et l’entrée HTTPS. Déployer dans un répertoire et un service propres, avec un utilisateur non privilégié et une procédure de retrait. Vérifier le réveil après redémarrage du service, les réponses locales puis HTTPS et l’absence de modifications des services existants.
- [x] Comparer les deux sources depuis le même poste, sur le même inventaire et le même scénario Maîtrise et Reliques. Répéter à froid et à chaud. Conserver les valeurs de prix comparées, le nombre de requêtes, les octets, les médianes de délai, la fraîcheur et le comportement pendant un refus amont. Conclure séparément sur le gain Windows et les mesures Linux effectivement disponibles.

## Premier relevé

Le 7 décembre, le flux WFHelper a répondu avec HTTP 200, un ETag et un corps de 2 523 169 octets. Il contenait 7 047 entrées au format attendu par Rust, dont 4 796 cotations. Le VPS OCI identifié dans les notes historiques répond à SSH et a refusé la clé locale testée. L’accès, l’hôte final et l’entrée HTTPS restent à confirmer avant déploiement.

Le pilote local sert 7 019 entrées compatibles dans 863 287 octets de JSON, soit 66 % de moins sur cet instantané. Le contrôle de boucle locale a obtenu HTTP 200, HTTP 304 avec ETag et HTTP 200 après redémarrage depuis le disque. Ce résultat porte sur le corps JSON avant compression et sur le service local. Les mesures comparatives des écrans et le déploiement VPS restent ouverts. Le code Rust permet d’activer ce fournisseur au lancement via `WFHELPER_PRICE_PILOT_URL`, avec un cache disque distinct par URL. Le lecteur est commun aux vues de cotation dans cette instance de test.

La comparaison des objets retenus avec le flux source donne les mêmes valeurs, dates et statuts pour les 7 019 entrées. Les 28 entrées écartées portent le statut `no_data` et échouent aux validations du format consommateur. L’unité systemd de test et la procédure de retrait sont dans `backend/price-cache-vps`. L’unité reste à vérifier sur l’hôte final.

Le planificateur de Reliques utilise les annonces en direct dans le mode standard et les moyennes des ventes clôturées sur 48 h dans le mode pilote. L’interface indique la méthode lorsque le pilote est actif. Une mesure de temps sur le parcours standard doit préciser ce changement de source. Pour contrôler l’équivalence du contenu, utiliser le même instantané de ventes clôturées pour les deux serveurs.

Le pilote teste maintenant gzip et ETag par représentation. Sur le même relevé, le transfert gzip observé est de 301 824 octets pour le flux amont et de 96 586 pour le pilote local. Le lecteur Rust est testé de bout en bout avec un flux gzip, une réponse 304 puis un serveur arrêté et une reprise du prix exact depuis le disque. Les six tests ciblés Rust passent. Le script de mesure refuse les répétitions immédiates contre l’amont public après observation d’un HTTP 429 et accepte une référence locale figée pour les répétitions.

Le pilote est installé sur `frontignan-agent-pilote` sous le compte sans sudo `wfhelper-pilot`. Node 24.20.0 ARM64 est installé dans `~/price-cache/runtime` après vérification SHA-256. Le service utilisateur `wfhelper-price-cache.service` démarre avec la session systemd de ce compte, conservée entre les connexions avec `Linger=yes`. Il conserve sa base dans `~/price-cache/state` et écoute sur `127.0.0.1:8789`. Réponses 200 gzip et 304 vérifiées sur le VPS, puis 304 avec le même ETag après remplacement du PID. Le port du pilote est le seul nouveau port dans le relevé des écoutes. L’hôte ne présentait aucune entrée HTTPS. La connexion de l’application au serveur distant reste à établir.

Pour retirer ce déploiement, ouvrir une session sous `wfhelper-pilot`, lancer `systemctl --user disable --now wfhelper-price-cache.service`, puis vérifier que le port 8789 est fermé. Remettre ensuite `Linger=no` avec `loginctl disable-linger` et conserver les fichiers de cotation pour permettre une remise en route. La procédure HTTPS sera ajoutée une fois le mode d’accès choisi.

## Vérification Windows installée

Installation et désinstallation vérifiées avec un paquet NSIS de débogage isolé. Le paquet a chargé un inventaire de test. Un relais local temporaire a récupéré les réponses par une commande SSH vers le service sur le VPS, avec validation de la clé hôte. Aucun accès public ni réglage de l’installation principale n’a été ajouté.

- Les deux sources servaient la génération `1796614376643`. Les caches écrits par l’application contiennent les mêmes 3 870 entrées, avec les mêmes valeurs, dates et statuts. Maîtrise propose 885 cotations applicables à cet inventaire. Le schéma de Rhino Prime est estimé à 18 platines dans les deux parcours qui lisent les ventes clôturées. L’offre en direct observée était de 16 platines.
- Le premier appel Maîtrise prenait 942 ms avec la source actuelle et 953 ms lors de la comparaison avec le pilote via SSH. Les appels à chaud prenaient respectivement 38 et 36 ms. Reliques, après chargement par Maîtrise, relisait la même valeur en 4 ms. Ces mesures portent sur les commandes de l’application et restent trop peu répétées pour conclure sur le délai d’affichage ou sur HTTPS.
- Le pilote a servi 96 586 octets gzip pour le premier appel. Après vieillissement contrôlé de la date de contrôle du cache disque et une réponse 503 simulée, les deux commandes affichaient un avertissement et conservaient la valeur de 18 platines après relance. Au retour du relais, la revalidation a reçu 304 sans corps.

## Comparaison répétée à contenu identique

Sur Windows, le relevé amont de la génération `1796614376643` et sa version compacte issue du VPS ont été rejoués sur la même boucle locale. Chaque condition a démarré une nouvelle instance installée et un cache vide pour isoler l’effet du volume transféré. L’ordre des deux sources a été alterné. Cinq essais par case, avec le même inventaire et le même objet. Les deux modes utilisaient les cotations clôturées sur 48 h. Chaque démarrage a transféré un relevé et le second appel a réutilisé le cache sans requête HTTP. Maîtrise a produit 885 cotations et le schéma de Rhino Prime était estimé à 18 platines dans toutes les conditions.

| Commande de l’application | Médiane à froid, relevé complet | Médiane à froid, relevé compact | Médiane à chaud, complet / compact |
|---|---:|---:|---:|
| Maîtrise | 726 ms | 688 ms | 37 / 37 ms |
| Reliques | 697 ms | 661 ms | 3 / 3 ms |

Le relevé compressé passe de 302 069 à 96 586 octets, soit 68 % de moins. Ce rejeu mesure le temps de réponse des commandes Rust depuis la WebView. La latence HTTPS, le temps jusqu’à l’affichage et les résultats Linux restent à mesurer. La comparaison ponctuelle depuis le VPS via SSH est documentée plus haut.

Le retrait du service utilisateur a été testé sur le VPS. La désactivation a fermé le port 8789 et conservé le fichier d’état à l’identique. La réactivation a rétabli HTTP 200. Le pilote reste actif en boucle locale.

## Temps jusqu’au premier prix affiché sous Windows

Avec le même paquet installé, le même inventaire et les deux relevés figés rejoués localement, cinq démarrages à froid par case ont mesuré le temps entre le clic et l’apparition du premier prix dans la WebView. Dans Maîtrise, le parcours commence au clic sur Feuille de route et poursuit avec Platine. Dans Reliques, le chronomètre part du clic sur Charger les prix de Lith B1, après chargement de la table de reliques.

| Vue | Complet, médiane et min–max | Compact, médiane et min–max |
|---|---:|---:|
| Maîtrise | 800 ms (737–912 ms) | 812 ms (741–915 ms) |
| Reliques | 660 ms (640–819 ms) | 744 ms (635–790 ms) |

Les prix affichés étaient identiques. Les séries se recouvrent et ce relevé ne démontre aucun gain d’affichage. Le transfert reste réduit de 68 %. Les entrées réseau du VPS ont été revérifiées. Seul le port 8789 est utilisé par le worker, sur la boucle locale. Le compte du pilote ne peut pas ajouter l’entrée système HTTPS. Aucun environnement Linux de bureau n’était disponible pour ces mesures.

Le 7 décembre, vérification de la fraîcheur sur le VPS. Les réponses 200 et 304 donnent la date de génération du relevé, 03:32:56 UTC, et la dernière validation réussie auprès de l’amont, 05:00:12 UTC. L’ETag du relevé compressé est resté identique. Un test local vérifie que la date résiste au redémarrage et n’avance pas sur un 429 ou un instantané invalide.

## Recette HTTPS privée

L’entrée de test a exposé uniquement `GET /v1/snapshot` sur HTTPS en boucle locale Windows, puis transmis la requête au VPS via SSH. Le certificat était approuvé dans le seul client de test. Pour la même génération et 7 019 entrées conservées, un relevé réseau a donné 191 ms et 301 824 octets pour la source, contre 29 ms et 96 586 octets avec le pilote. La requête conditionnelle du pilote a donné 304, sans corps, en 18 ms. Ce relevé unique ne donne pas une médiane du trajet réseau.

Dans le paquet NSIS installé avec cette URL HTTPS, Maîtrise a chargé 885 cotations dont Rhino Prime à 18 platines en 706 ms à froid puis 37 ms à chaud. Reliques, après chargement de Maîtrise, a relu 18 platines en 4 ms. Avec un fichier de certificat invalide, le client a signalé l’erreur et a conservé le prix issu du disque. Au rétablissement du certificat, la revalidation a conservé la cotation sans avertissement.

## Recette HTTPS publique

L’adresse IPv4 réservée `82.70.239.253` sert uniquement `GET /v1/snapshot` avec un certificat public reconnu par Windows. Le paquet NSIS de test a chargé puis enregistré la même génération et le même ETag depuis le réseau du PC. Depuis une sortie Internet distincte passant par le proxy CONNECT temporaire sur `frontignan-ci-dedie`, le cache disque de l’URL a été mis de côté avant le lancement. Le client a validé TLS avec le magasin normal, recréé son cache et retrouvé 18 platines dans Reliques (930 ms à froid) puis dans Maîtrise parmi 885 cotations (38 ms à chaud). Le proxy était limité à la destination du pilote et paramétré dans le processus de test.

Sur un relevé réseau public, la source a transféré 302 069 octets en 184 ms, contre 96 586 octets en 32 ms pour le pilote. La conditionnelle du pilote a rendu 304 en 6 ms sans corps. Les 7 019 entrées conservées sont identiques sur la même génération. Ces délais publics sont des échantillons uniques. Les médianes de rendu sur le rejeu contrôlé restent la référence pour évaluer l’effet de la compaction seule.

Le proxy temporaire de recette a été fermé après vérification de trois CONNECT vers l’URL depuis le second VPS. Le certificat public est géré par Caddy et dispose d’une fenêtre de renouvellement automatique. Le renouvellement effectif reste à observer au premier cycle. La procédure de retrait de l’entrée publique et des seules règles réseau dédiées est consignée dans `D:/Codex/ops/wfhelper-prices-public-20261207/exploitation.md`.

Le pilote sert des estimations agrégées pour deux fonctionnalités complémentaires, sans comptes ni annonces individuelles. Les [conditions d’utilisation de Warframe.market](https://warframe.market/tos) demandent une prise de contact avant la diffusion d’une application utilisant l’API. La source publique par défaut reste celle de la version actuelle. La diffusion dans un paquet destiné aux utilisateurs relève d’un lot distinct.

## Activation pour les builds de test

Après la recette du pilote, le VPS devient la source par défaut des nouvelles builds de bureau Windows et Linux pour les essais du groupe. Les paquets déjà compilés conservent leur configuration d’origine. Le réglage `WFHELPER_PRICE_PILOT_URL=upstream` permet de refaire une mesure avec la source historique. Les prix valides restent disponibles dans le cache disque en cas de panne.
