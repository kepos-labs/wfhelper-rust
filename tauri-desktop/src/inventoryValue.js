import { quote, unitPlatinum } from './inventoryDisplay.js';
import { rankedRows } from './inventoryRanks.js';
import { inventoryGroup } from './inventoryGroups.js';

export function withRankPrices(report) {
  for (const [id, ranks] of Object.entries(report.ranks ?? {})) {
    if (Object.hasOwn(report.items, id)) report.items[id].ranks = ranks;
  }
  return report.items;
}

export function nextPriceExpiry(items, received, now) {
  let next = Infinity;
  for (const item of Object.values(items)) {
    for (const sale of item.ranks ? [item, ...Object.values(item.ranks)] : [item]) {
      const expiration = received + sale.ttl_ms;
      if (expiration > now) next = Math.min(next, expiration);
    }
  }
  return next;
}

export function dashboardValuation(report, received) {
  const items = withRankPrices(report);
  const rows = (report.stocks ?? []).map(row => ({
    ...row, group: inventoryGroup(row), quantity: BigInt(row.quantity),
  }));
  return { stocks: rankedRows(rows, report.mod_ranks, items), items, received };
}

const number = new Intl.NumberFormat('fr-FR');

// An unknown total and a confirmed zero have different meanings.
export function valuationLabel(totals, currency) {
  const unknown = totals[currency + 'Unknown'];
  if (currency === 'platinum' && unknown && unknown === totals.counted) return 'Inconnu';
  if (currency === 'ducats' && unknown && !totals.ducats) return 'Inconnus';
  return (unknown ? 'Au moins ' : '') + number.format(totals[currency]);
}

const pricePrecision = 1_000_000n;

function priceUnits(value) {
  if (!Number.isFinite(value) || value <= 0 || value >= 1e15) return null;
  const [whole, fraction] = value.toFixed(6).split('.');
  const units = BigInt(whole) * pricePrecision + BigInt(fraction);
  return units > 0n ? units : null;
}

// Compare a single complete set with its recipe, not with the entire owned pile.
export function setPartValue(row, valuation, now) {
  if (row.group !== 'sets' || !row.parts?.length) return null;
  let total = 0;
  for (const part of row.parts) {
    const required = Number(part.required);
    const price = quote(part, valuation, now, 'platinum');
    if (!Number.isSafeInteger(required) || required < 1 || price == null) return null;
    total += required * price;
  }
  return Number.isFinite(total) ? total : null;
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
