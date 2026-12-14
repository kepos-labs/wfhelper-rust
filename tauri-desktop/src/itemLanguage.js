// Same vocabulary as Electron src/lib/gameLanguage.ts, without its IPC store.
export const gameLanguages = {
  en: 'English', de: 'Deutsch', es: 'Español', fr: 'Français', it: 'Italiano',
  ja: '日本語', ko: '한국어', pl: 'Polski', pt: 'Português', ru: 'Русский',
  tc: '繁體中文', th: 'ไทย', tr: 'Türkçe', uk: 'Українська', zh: '简体中文',
};
const key = 'game-language';
const cache = new Map();

export function readLanguage() {
  try {
    const value = localStorage.getItem(key);
    if (Object.hasOwn(gameLanguages, value)) return value;
  } catch { /* use the display language */ }
  return 'auto';
}

export function rewardLanguage(choice = readLanguage()) {
  if (choice === 'auto' || choice === 'fr') return 'fr-FR';
  return choice === 'en' ? 'en-US' : null;
}

export function saveLanguage(value) {
  if (value !== 'auto' && !Object.hasOwn(gameLanguages, value)) throw new Error('Langue inconnue.');
  localStorage.setItem(key, value);
  cache.clear();
}

export function watchCatalog(invoke, listen, update) {
  let disposed = false;
  let stop;
  let observed = false;
  let etag = null;
  function apply(status) {
    if (disposed || !status) return;
    observed = true;
    const changed = etag !== status.etag;
    if (changed) {
      etag = status.etag;
      cache.clear();
    }
    update(status, changed);
  }
  // Subscribe first so a delayed startup snapshot cannot undo a newer event.
  listen('catalog-updated', ({ payload }) => apply(payload))
    .catch(() => null)
    .then(async unlisten => {
      if (disposed) return unlisten?.();
      stop = unlisten;
      const status = await invoke('catalog_status');
      if (!observed) apply(status);
    }).catch(() => {});
  return () => { disposed = true; stop?.(); };
}

export async function itemNames(invoke, choice = readLanguage()) {
  const language = choice === 'auto' ? 'fr' : choice;
  if (!cache.has(language)) {
    const request = Promise.resolve().then(() => invoke('localized_item_names', { language }));
    cache.set(language, request);
    request.catch(() => { if (cache.get(language) === request) cache.delete(language); });
  }
  return await cache.get(language).catch(() => null);
}

export function localizeRows(rows, names, productIds = null) {
  if (!names || !rows) return rows;
  return rows.map(row => {
    const id = row.product_id ?? productIds?.get(row.id) ?? row.id;
    const label = !row.build && Object.hasOwn(names, id) ? names[id] : null;
    return label && row.name !== label ? { ...row, originalName: row.name, name: label } : row;
  });
}

export function localizeRelics(relics, names) {
  if (!names) return relics;
  const variant = entry => !entry ? entry : {
    ...entry,
    rewards: entry.rewards.map(reward => {
      const label = names[reward.item_id];
      if (!label || label === reward.name) return reward;
      // Single and multi-copy drops can have the same item ID.
      const copies = reward.name.match(/^\d+\s*[x×]\s+/i)?.[0] ?? '';
      return { ...reward, displayName: copies + label };
    }),
  };
  return relics.map(relic => ({
    ...relic, variants: relic.variants.map(variant), unrefined: variant(relic.unrefined),
  }));
}

export function localizePlan(plan, names, products) {
  if (!plan || !names) return plan;
  return { ...plan, lines: localizeRows(plan.lines, names), subcrafts: localizeRows(plan.subcrafts, names, products) };
}
