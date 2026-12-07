# Cache pilote de cotations

Utiliser Node.js 22 ou 24. Le worker écoute sur `127.0.0.1:8789` et initialise le cache à partir du flux WFHelper. Le point de terminaison est `GET /v1/snapshot`. Il renvoie 503 tant que le premier instantané valide manque.

## Vérification locale

```sh
node --test backend/price-cache-vps/cache.test.mjs
node backend/price-cache-vps/server.mjs
curl -fsS -D - -o /dev/null http://127.0.0.1:8789/v1/snapshot
```

Le service accepte `WFHELPER_PRICE_CACHE_PATH` pour séparer les essais. Les builds de bureau utilisent par défaut `https://82.70.239.253/v1/snapshot`. Pour comparer avec le flux historique, lancer l’application avec `WFHELPER_PRICE_PILOT_URL=upstream`. Pour un essai local, définir cette variable sur `http://127.0.0.1:8789/v1/snapshot`. Chaque source a son propre cache disque.

Les réponses 200 et 304 indiquent la génération de l’instantané dans `X-WFHelper-Snapshot-At` et la dernière vérification réussie auprès de la source dans `X-WFHelper-Upstream-Checked-At`. Ce dernier en-tête apparaît après le premier 200 ou 304 obtenu de la source. Une panne conserve la dernière date de vérification et les cotations.

Pour un essai HTTPS privé avec une URL `https://127.0.0.1:PORT/v1/snapshot`, `WFHELPER_PRICE_PILOT_CA_PEM` peut désigner le certificat d’autorité PEM de l’essai. La confiance est limitée à cette connexion. Les URL publiques utilisent la confiance normale du système.

Pour mesurer les octets réellement transférés, le délai jusqu’à la réponse et la réutilisation via ETag, lancer `node backend/price-cache-vps/measure-transfer.mjs PILOT_URL`. Le nombre de répétitions est limité à une contre le flux public. Pour des répétitions immédiates, fournir un point de terminaison de référence local avec le même relevé figé comme troisième argument. Les valeurs sont comparables seulement si les générations correspondent.

## Installation sur un VPS autorisé

Vérifier que Node se trouve à `/usr/bin/node` et que le port local est libre. Installer les deux fichiers JavaScript sous `/opt/wfhelper-price-cache`, propriété de root, en lecture pour le service. Installer l’unité `wfhelper-price-cache.service` sous `/etc/systemd/system`, puis exécuter `systemctl daemon-reload` et `systemctl enable --now wfhelper-price-cache`. La base locale se trouve sous `/var/lib/wfhelper-price-cache`.

Vérifier HTTP 200 et l’ETag sur la boucle locale, puis tester HTTP 304 avec `If-None-Match`. Redémarrer le service et vérifier que l’instantané est servi depuis le disque. Pour le pilote distant, ajouter une route dédiée dans l’entrée HTTPS existante, avec les restrictions d’accès du pilote. Retirer cette route puis désactiver l’unité avec `systemctl disable --now wfhelper-price-cache` pour revenir à la configuration précédente.
