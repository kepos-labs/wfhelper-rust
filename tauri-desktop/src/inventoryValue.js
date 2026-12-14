import { unitPlatinum } from './inventoryDisplay.js';

const pricePrecision = 1_000_000n;

function priceUnits(value) {
  if (!Number.isFinite(value) || value <= 0 || value >= 1e15) return null;
  const [whole, fraction] = value.toFixed(6).split('.');
  const units = BigInt(whole) * pricePrecision + BigInt(fraction);
  return units > 0n ? units : null;
}

export function inventoryValue(rows, estimates, scope, minPlatinum, received, now) {
  let total = 0n;
  let ducats = 0n;
  let counted = 0;
  let platinumUnknown = 0;
  let ducatsUnknown = 0;
  for (const row of rows) {
    if (row.build || row.group === 'sets' || row.quantity <= 0n) continue;
    const estimate = Object.hasOwn(estimates, row.id) ? estimates[row.id] : null;
    if (!estimate || (scope === 'prime' && !estimate.prime_part)) continue;
    const price = priceUnits(unitPlatinum(row, estimate, received, now));
    if (price != null && price < BigInt(minPlatinum) * pricePrecision) continue;
    counted++;
    if (price == null) platinumUnknown++;
    else total += price * row.quantity;
    if (estimate.prime_part) {
      if (Number.isSafeInteger(estimate.ducats) && estimate.ducats > 0) ducats += BigInt(estimate.ducats) * row.quantity;
      else ducatsUnknown++;
    }
  }
  return { platinum: (total + pricePrecision / 2n) / pricePrecision, ducats, counted, platinumUnknown, ducatsUnknown };
}
