// Live orders and missing prices are retried sooner than cached sales.
const refreshInterval = 300_000;

export function mergeQuotes(previous, response, started) {
  const entries = { ...previous };
  for (const [id, price] of Object.entries(response.prices)) {
    const ttl = response.ttl_ms?.[id];
    const remaining = Number.isFinite(ttl) ? Math.max(0, ttl) : refreshInterval;
    const duration = response.from_snapshot && price != null ? remaining : Math.min(refreshInterval, remaining);
    const at = response.from_snapshot ? response.observed_at?.[id] : started;
    entries[id] = { price, ducats: response.ducats?.[id] ?? previous[id]?.ducats, at,
      expires: started + duration, fromSnapshot: response.from_snapshot === true };
  }
  return entries;
}

export function readQuotes(entries, ids, now) {
  const observed = ids.filter(id => Object.hasOwn(entries, id));
  if (!observed.length) return null;
  const valid = observed.filter(id => entries[id].expires > now);
  const dates = valid.filter(id => entries[id].price > 0).map(id => entries[id].at);
  const known = dates.length && dates.every(t => Number.isSafeInteger(t) && t > 0);
  const sources = new Set(observed.map(id => entries[id].fromSnapshot));
  return {
    prices: Object.fromEntries(valid.map(id => [id, entries[id].price])),
    ducats: Object.fromEntries(observed.map(id => [id, entries[id].ducats])),
    complete: valid.length === ids.length && valid.every(id => entries[id].price != null),
    observed: known ? new Date(Math.min(...dates)).toLocaleString('fr-FR') : null,
    sourceLabel: valid.length < observed.length ? 'Prix expirés à actualiser'
      : sources.size > 1 ? 'Ventes clôturées sur 48 h et offres de vente à l’unité'
      : sources.has(true) ? 'Ventes clôturées sur 48 h' : 'Offres de vente à l’unité',
  };
}

// One timer per mounted view, even when it contains hundreds of cards.
export function scheduleExpiry(entries, update) {
  let handle;
  function tick() {
    const now = Date.now();
    update(now);
    let next = Infinity;
    for (const { expires } of Object.values(entries)) {
      if (expires > now) next = Math.min(next, expires);
    }
    if (Number.isFinite(next)) handle = setTimeout(tick, next - now);
  }
  tick();
  return () => clearTimeout(handle);
}
