function tradeItemKey(item) {
  const rank = item.name.match(/\(\s*(?:riven\s+)?rank\s*(\d+)\s*\)$/i)?.[1] ?? null;
  // The dialog supplies a roll label, but no unique instance ID for an unveiled Riven.
  if (/\(\s*riven\s+rank\s*\d+\s*\)$/i.test(item.name)) return null;
  if (item.internalName) return JSON.stringify(['internal', item.internalName, rank]);
  if (item.marketSlug) return JSON.stringify(['market', item.marketSlug, rank]);
  return null;
}

export function summarizeTradeItems(rows) {
  const items = new Map();
  let unidentified = 0n;
  let unallocated = 0n;
  for (const row of rows) {
    const platinum = BigInt(row.platinum);
    const pricedDirection = row.kind === 'Vente' ? 'Donné' : row.kind === 'Achat' ? 'Reçu' : null;
    const entries = row.items.map((item) => ({ item, key: tradeItemKey(item), quantity: BigInt(item.quantity) }));
    const first = entries[0];
    const realized = pricedDirection && first?.key && platinum > 0n && !row.itemsIncomplete
      && entries.every(({ item, key }) => item.direction === pricedDirection && key === first.key);
    let pricedQuantity = 0n;
    for (const { item, key, quantity } of entries) {
      if (!key) {
        unidentified += quantity;
        continue;
      }
      if (!items.has(key)) {
        items.set(key, {
          key, name: item.name, identifier: item.internalName || item.marketSlug, aliases: new Set(),
          bought: 0n, sold: 0n, swappedIn: 0n, swappedOut: 0n, other: 0n,
          pricedBought: 0n, pricedSold: 0n, spent: null, received: null,
        });
      }
      const total = items.get(key);
      for (const alias of [item.name, item.internalName, item.marketSlug]) {
        if (alias) total.aliases.add(alias.toLocaleLowerCase());
      }
      if (item.direction === 'Reçu' && row.kind === 'Achat') total.bought += quantity;
      else if (item.direction === 'Donné' && row.kind === 'Vente') total.sold += quantity;
      else if (item.direction === 'Reçu' && row.kind === 'Échange') total.swappedIn += quantity;
      else if (item.direction === 'Donné' && row.kind === 'Échange') total.swappedOut += quantity;
      else total.other += quantity;
      if (realized) pricedQuantity += quantity;
    }
    if (realized) {
      const total = items.get(first.key);
      if (row.kind === 'Vente') {
        total.received = (total.received ?? 0n) + platinum;
        total.pricedSold += pricedQuantity;
      } else {
        total.spent = (total.spent ?? 0n) + platinum;
        total.pricedBought += pricedQuantity;
      }
    } else {
      unallocated += platinum;
    }
  }
  return {
    unidentified,
    unallocated,
    items: [...items.values()].sort((a, b) => a.name.localeCompare(b.name, 'fr') || a.key.localeCompare(b.key)),
  };
}

export function averagePrice(amount, units) {
  if (amount === null || units === 0n) return null;
  const cents = (amount * 100n + units / 2n) / units;
  return [cents / 100n, (cents % 100n).toString().padStart(2, '0')];
}

// Based on WFHelper's FIFO replay in src/lib/stats/tradeAnalytics.ts (MIT).
// Allocate a unit price only when the ledger identifies the entire paid side.
export function fifoCostBasis(rows) {
  const result = { sold: 0n, matched: 0n, unknown: 0n, revenue: 0n, cost: 0n, margin: null };
  const lots = new Map();
  // Tauri serializes ISO dates with offsets. Compare instants before breaking
  // ties in favour of purchases, retaining input order within each side.
  const ordered = rows.map(row => ({ row, time: new Date(row.date).getTime() }))
    .sort((a, b) => a.time - b.time || Number(b.row.kind === 'Achat') - Number(a.row.kind === 'Achat'));
  for (const { row } of ordered) {
    const direction = row.kind === 'Achat' ? 'Reçu' : 'Donné';
    const entries = row.items.filter(item => item.direction === direction)
      .map(item => ({ key: tradeItemKey(item), units: BigInt(item.quantity) }));
    const units = entries.reduce((sum, item) => sum + item.units, 0n);
    if (!units) continue;
    const priced = row.kind !== 'Échange' && !row.itemsIncomplete && entries[0].key
      && entries.length === row.items.length && entries.every(item => item.key === entries[0].key);
    const amount = priced ? BigInt(row.platinum) * 100n : null;
    let offset = 0n;

    for (const entry of entries) {
      if (row.kind === 'Vente') result.sold += entry.units;
      if (!entry.key) continue;
      if (!lots.has(entry.key)) lots.set(entry.key, { entries: [], first: 0 });
      const queue = lots.get(entry.key);
      if (row.kind === 'Achat') {
        queue.entries.push({ total: amount, units, offset, used: 0n, length: entry.units });
        offset += entry.units;
        continue;
      }

      let left = entry.units;
      while (left && queue.first < queue.entries.length) {
        const lot = queue.entries[queue.first];
        const available = lot.length - lot.used;
        const take = left < available ? left : available;
        if (row.kind === 'Vente' && amount !== null && lot.total !== null) {
          result.matched += take;
          result.revenue += amount * (offset + take) / units - amount * offset / units;
          const start = lot.offset + lot.used;
          result.cost += lot.total * (start + take) / lot.units - lot.total * start / lot.units;
        }
        lot.used += take;
        left -= take;
        offset += take;
        if (lot.used === lot.length) queue.first++;
      }
      offset += left;
    }
  }
  result.unknown = result.sold - result.matched;
  if (result.matched) result.margin = result.revenue - result.cost;
  return result;
}
