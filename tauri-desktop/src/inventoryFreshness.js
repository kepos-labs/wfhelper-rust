const hour = 3600_000;

// last_import is the file timestamp in seconds, independent of price refreshes.
export function inventoryFreshness(source, now) {
  if (!source) return { state: 'pending', label: 'Vérification de l’inventaire…' };
  if (source.disabled) return { state: 'disabled', label: 'Sans inventaire' };
  if (!['ready', 'previous'].includes(source.state)) {
    return { state: 'unavailable', label: 'Inventaire indisponible' };
  }
  const time = source.last_import * 1000;
  const valid = Number.isSafeInteger(source.last_import) && time > 0 && time <= now;
  const age = now - time;
  const previous = source.state === 'previous';
  const state = previous ? 'previous' : !valid ? 'unknown' : age > hour ? 'old' : 'ready';
  const label = {
    previous: 'Dernier inventaire valide conservé',
    unknown: 'Inventaire chargé',
    old: 'Inventaire ancien',
    ready: 'Inventaire chargé',
  }[state];
  const elapsed = !valid ? (time > now ? 'date future' : 'date inconnue')
    : age >= 24 * hour ? Math.floor(age / (24 * hour)) + ' j'
    : age >= hour ? Math.floor(age / hour) + ' h ' + Math.floor(age % hour / 60000) + ' min'
    : age >= 60000 ? Math.floor(age / 60000) + ' min' : 'moins d’une minute';
  return { state, label: label + ' · ' + elapsed, date: valid ? new Date(time).toLocaleString('fr-FR') : null };
}

export function inventoryOrigin(source) {
  if (!source || source.disabled) return '';
  if (!source.automatic) return source.aleca ? 'Cache AlecaFrame' : 'Fichier JSON';
  const path = (source.accepted_path ?? source.path ?? '').replaceAll('\\', '/').toLowerCase();
  if (path.endsWith('/lab.kepos.wfhelper/api-helper/inventory.json')) return 'Helper · WFHelper Rust';
  if (path.endsWith('/wfhelper/api-helper/inventory.json')) return 'Helper · WFHelper Electron';
  return 'Warframe API Helper';
}
