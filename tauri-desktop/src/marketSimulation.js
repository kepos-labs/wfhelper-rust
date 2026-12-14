// Adapted from WFHelper's pricingStrategies.ts and wfmOrders.ts (MIT).
export function simulateSale({ listings, available, quantity, strategy = 'match', current = null }) {
  const unavailable = reason => ({ price: null, reason });
  if (!Number.isSafeInteger(quantity) || quantity < 1) return unavailable('invalid-quantity');
  if (typeof available !== 'bigint') return unavailable('unknown-stock');
  if (available < BigInt(quantity)) return unavailable('insufficient-stock');

  const prices = listings
    .filter(order => (order.status === 'online' || order.status === 'ingame')
      && order.platinum > 0 && order.per_trade > 0 && order.quantity >= order.per_trade)
    .map(order => Math.round(order.platinum / order.per_trade * 100) / 100)
    .filter(price => Number.isFinite(price) && price > 0);
  if (prices.length === 0) return unavailable('missing-price');

  const cheapest = prices.reduce((a, b) => Math.min(a, b));
  const unit = strategy === 'minus-one' ? Math.max(1, cheapest - 1) : cheapest;
  const price = Math.round(unit * quantity);
  if (!Number.isSafeInteger(price) || price < 1) return unavailable('missing-price');
  if (!Number.isSafeInteger(current) || current <= price) return { price, reason: null };
  if (prices.filter(unit => unit * quantity < current).length < 3) {
    return { price: current, reason: 'depth' };
  }
  const allowedDrop = Math.max(1, Math.min(Math.floor(current * 15 / 100), 30));
  return current - price > allowedDrop
    ? { price: current - allowedDrop, reason: 'max-drop' }
    : { price, reason: null };
}
