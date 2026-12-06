export const BARO_WISHES_KEY = 'wfhelper-rust:baro-wishes';
export const BARO_ALERTS_KEY = 'wfhelper-rust:baro-wish-alerts';
export const BARO_WISHES_EVENT = 'baro-wishes-changed';

export function normalizeBaroWishes(raw) {
  if (raw == null || typeof raw !== 'object' || Array.isArray(raw)) return {};
  return Object.fromEntries(Object.entries(raw).filter(([id, item]) =>
    id.startsWith('/Lotus/') && id.length <= 512 && typeof item?.name === 'string'
      && Number.isSafeInteger(item.quantity) && item.quantity >= 1 && item.quantity <= 99
  ).slice(0, 500));
}

export function changeBaroWish(storage, fallback, offer, quantity) {
  let latest = fallback;
  try {
    const raw = storage.getItem(BARO_WISHES_KEY);
    if (raw != null) latest = normalizeBaroWishes(JSON.parse(raw));
  } catch {}
  if (!offer.id.startsWith('/Lotus/') || offer.id.length > 512 || !Number.isSafeInteger(quantity)
    || quantity < 0 || quantity > 99 || typeof offer.name !== 'string') {
    return { wishes: latest, accepted: false, persisted: false };
  }
  if (quantity > 0 && !Object.hasOwn(latest, offer.id) && Object.keys(latest).length >= 500) {
    return { wishes: latest, accepted: false, persisted: false };
  }
  const wishes = { ...latest };
  if (quantity === 0) delete wishes[offer.id];
  else wishes[offer.id] = { name: offer.name, quantity };
  try {
    storage.setItem(BARO_WISHES_KEY, JSON.stringify(wishes));
    return { wishes, accepted: true, persisted: true };
  } catch {
    return { wishes, accepted: true, persisted: false };
  }
}

export function availableBaroWishes(visit, wishes, now, prior) {
  if (!Number.isSafeInteger(visit?.start) || !Number.isSafeInteger(visit.end)
    || now < visit.start || now >= visit.end) return [];
  const seen = new Set(prior?.start === visit.start && Array.isArray(prior.ids) ? prior.ids : []);
  const available = new Map();
  for (const offer of visit.inventory ?? []) {
    if (!seen.has(offer.id) && Object.hasOwn(wishes, offer.id) && wishes[offer.id]?.quantity > 0) {
      available.set(offer.id, offer.name);
    }
  }
  return [...available.entries()].map(([id, name]) => ({ id, name }));
}
