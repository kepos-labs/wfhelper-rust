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
