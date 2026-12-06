export const BARO_WISHES_KEY = 'wfhelper-rust:baro-wishes';
export const BARO_ALERTS_KEY = 'wfhelper-rust:baro-wish-alerts';
export const BARO_WISHES_EVENT = 'baro-wishes-changed';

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
