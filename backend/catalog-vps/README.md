# Catalogue public WFHelper Rust

Le service distribue uniquement les données publiques de warframe-public-export-plus et @wfcd/items. Aucune requête ne contient l’inventaire. La version 1 regroupe recettes, composants, reliques et noms dans les quinze langues du jeu. Les noms de schémas sont construits avec le résultat de la recette et le motif traduit BlueprintAndItem.

Le générateur vérifie les versions, les empreintes SHA-512 du registre npm et les tables JSON, sans exécuter les paquets. Une publication atomique remplace le pointeur current après validation. Les trois derniers fichiers compressés sont conservés. Incrémenter GENERATOR quand la transformation change sans nouvelle version amont. Pour une correction, régénérer une nouvelle révision avec les mêmes versions ou des versions supérieures, car le client refuse les retours en arrière.

## Exploitation

Avec Python 3.12 et OpenSSL 3, installer ensemble catalog.py, audit.py, equipment.py, rotations.py, bounties.py, syndicates.py et signing.py dans ~/catalog-v1 et les trois unités dans ~/.config/systemd/user du compte de service. Le gestionnaire utilisateur doit rester actif après déconnexion.

La génération 4 requiert CATALOG_KEY et CATALOG_KEY_ID dans le processus de génération. Le serveur lit uniquement les fichiers .gz et .sig associés au même condensat. Transmettre X-WFHelper-Manifest au client sans modification. Ne jamais copier la clé privée dans le dépôt. Une clé de remplacement nécessite de distribuer d’abord son identifiant et sa clé publique dans les clients. Une révocation nécessite de retirer la clé compromise du client. Ne jamais réutiliser un identifiant pour une clé différente.

Lors d’une rotation planifiée, changer ensemble CATALOG_KEY et CATALOG_KEY_ID après distribution du client qui accepte les deux clés. Lancer `catalog.py refresh` avec Python. Vérifier que le précédent ETag reçoit HTTP 200 avec le nouvel identifiant de signature, puis que le nouvel ETag reçoit HTTP 304. Le générateur renouvelle la date et l’ETag même à données constantes.

Les clients avec vérification Ed25519 refusent les caches non signés, y compris ceux des versions antérieures. Le premier lancement de cette version nécessite donc une connexion pour bénéficier des données en ligne. En cas de panne ultérieure, la copie précédente signée reste utilisable. Les paquets plus anciens ignorent le nouvel en-tête.

```sh
cd ~/catalog-v1
systemctl --user daemon-reload
systemctl --user start wfhelper-catalog-refresh.service
systemctl --user enable --now wfhelper-catalog.service wfhelper-catalog-refresh.timer
systemctl --user list-timers wfhelper-catalog-refresh.timer
journalctl --user -u wfhelper-catalog-refresh.service -n 10
journalctl --user -t wfhelper-catalog-refresh -p err --since yesterday
curl -fsS --compressed http://127.0.0.1:8790/v1/catalog | sha256sum
```

Le journal privé du compte de service reçoit une entrée de priorité erreur à chaque échec du générateur, y compris si systemd interrompt le processus. Aucun message ne quitte le VPS. Filtrer par identifiant de journal avec `-t` pour retrouver aussi les messages des processus courts. Vérifier la dernière exécution et le prochain passage du timer avant de relancer. Une source de mises à prix temporairement indisponible avec tables précédentes utilisables reste un avertissement.

Le proxy HTTPS transmet uniquement GET /v1/catalog sans paramètres à 127.0.0.1:8790. Conserver Accept-Encoding, ETag et If-None-Match. Vérifier la réponse 304 avec l’ETag entre guillemets. Pour suspendre les mises à jour, arrêter le timer. Pour retirer ce service, retirer ce seul bloc du proxy puis désactiver son timer et son serveur. Laisser le service de prix et /v1/snapshot en place.

Le client vérifie le cache local au démarrage puis contacte le service toutes les six heures. Un import manuel de recettes reste prioritaire. Un ancien fichier sans provenance qui diffère du catalogue est préservé jusqu’au chargement public explicite dans la Fonderie. Les noms intégrés restent disponibles au premier démarrage hors connexion.

Depuis ce répertoire, exécuter `python -B -m unittest -v` pour tester le contrat HTTP et la conservation du dernier relevé valide.

## Générateur 3

Les nouveaux champs equipment et varzia complètent le schéma 1. Les clients antérieurs peuvent les ignorer. Les clients récents continuent à lire les générations 1 et 2 avec les tables embarquées. Les calculs de Maîtrise utilisent un seul graphe d’équipement par session pour maintenir les références empruntées des fiches. Si un autre graphe arrive pendant la session, Réglages signale le redémarrage nécessaire. Les ensembles spéciaux issus de la référence Electron et les packs officiels absents des exports restent embarqués.

Avant le remplacement du catalogue, le générateur compare les identifiants, les composants et les noms avec la génération courante. Le journal contient les différences agrégées et les diagnostics. Une erreur empêche la publication. Le cache Rust conserve aussi la génération antérieure vérifiée en cas de corruption locale.
