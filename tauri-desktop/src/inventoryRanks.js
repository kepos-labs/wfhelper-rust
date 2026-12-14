export function isRankedGroup(group) {
  return group === 'mods' || group === 'arcanes';
}

// The backend counts physical copies once across Upgrades, RawUpgrades and Arcanes.
// Split only the display rows. Reservations still refer to the original stock.
export function rankedRows(rows, byCategory, estimates) {
  if (!byCategory) return rows;
  const groups = new Map();
  for (const row of rows) {
    if (!isRankedGroup(row.group) || groups.get(row.id) === null) continue;
    const stock = byCategory[row.category]?.[row.id];
    const counts = groups.get(row.id) ?? new Map();
    groups.set(row.id, counts);
    if (!stock) {
      groups.set(row.id, null);
      continue;
    }
    const cap = stock.max_rank ?? estimates[row.id]?.max_rank;
    const add = (rank, n) => counts.set(rank, (counts.get(rank) ?? 0n) + BigInt(n));
    add(0, stock.unranked);
    add(null, stock.unknown);
    let total = BigInt(stock.unranked) + BigInt(stock.unknown);
    for (const { rank, quantity } of stock.ranks) {
      add(cap != null && rank > cap ? null : rank, quantity);
      total += BigInt(quantity);
    }
    if (total !== row.quantity) groups.set(row.id, null);
  }
  const emitted = new Set();
  return rows.flatMap(row => {
    const counts = groups.get(row.id);
    if (!isRankedGroup(row.group) || !counts) return [row];
    if (emitted.has(row.id)) return [];
    emitted.add(row.id);
    const entries = [...counts].filter(([, n]) => n > 0n)
      .sort(([a], [b]) => (a ?? Infinity) - (b ?? Infinity));
    return entries.map(([rank, quantity]) => ({
      ...row, key: JSON.stringify([row.group === 'arcanes' ? 'arcane' : 'mod', row.id, rank]), rank, quantity,
      maxRank: byCategory[row.category][row.id].max_rank ?? estimates[row.id]?.max_rank,
      search: (row.search ?? '') + (rank == null ? ' rang inconnu' : ' rang ' + rank + ' r' + rank),
    }));
  });
}
