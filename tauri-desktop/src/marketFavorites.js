export const favoriteKey = (item) => JSON.stringify([item.slug, item.rank, item.subtype]);

const token = (value) => typeof value === 'string' && /^[a-z0-9_-]{1,128}$/.test(value);
export const MAX_ALERT_PRICE = 999999;

export function marketAlert(side, price) {
  if (!['buy', 'sell'].includes(side) || typeof price !== 'string' ||
      !/^\d{1,6}(?:\.\d{1,2})?$/.test(price) || Number(price) <= 0 || Number(price) > MAX_ALERT_PRICE) return null;
  return { side, price };
}

export function bestMarketOrder(orderBook, side) {
  let best = null;
  for (const order of orderBook?.[side === 'buy' ? 'sell' : 'buy'] ?? []) {
    const { platinum, per_trade: lot, quantity } = order;
    if (![platinum, lot, quantity].every(Number.isSafeInteger) || platinum <= 0 || lot <= 0 || quantity < lot) continue;
    if (!best) best = order;
    else {
      const difference = BigInt(platinum) * BigInt(best.per_trade) - BigInt(best.platinum) * BigInt(lot);
      if (side === 'buy' ? difference < 0n : difference > 0n) best = order;
    }
  }
  return best;
}

export function evaluatedMarketAlert(orderBook, alert) {
  const best = bestMarketOrder(orderBook, alert.side);
  if (!best) return null;
  const [whole, cents = ''] = alert.price.split('.');
  const threshold = BigInt(whole) * 100n + BigInt(cents.padEnd(2, '0'));
  const delta = BigInt(best.platinum) * 100n - BigInt(best.per_trade) * threshold;
  return { order: best, met: alert.side === 'buy' ? delta <= 0n : delta >= 0n };
}

export function marketFavorites(value) {
  if (!Array.isArray(value)) return [];
  const items = new Map();
  for (const candidate of value) {
    if (!token(candidate?.slug) || typeof candidate.name !== 'string' ||
        candidate.name.trim() === '' || candidate.name.length > 240) continue;
    const rank = candidate.rank ?? null;
    const subtype = candidate.subtype ?? null;
    if (rank !== null && (!Number.isInteger(rank) || rank < 0 || rank > 100)) continue;
    if (subtype !== null && !token(subtype)) continue;
    const entry = { slug: candidate.slug, name: candidate.name.trim(), rank, subtype };
    const alert = marketAlert(candidate.alert?.side, candidate.alert?.price);
    if (alert) entry.alert = alert;
    items.set(favoriteKey(entry), entry);
  }
  return [...items.values()];
}
