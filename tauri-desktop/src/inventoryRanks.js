// The backend counts each canonical mod once across RawUpgrades and Upgrades.
// Split only the display rows. Reservations still refer to the original stock.
export function rankedRows(rows, byId, estimates) {
  if (!byId) return rows;
  const totals = new Map();
  for (const row of rows) {
    if (row.group === 'mods' && Object.hasOwn(byId, row.id)) {
      totals.set(row.id, (totals.get(row.id) ?? 0n) + row.quantity);
    }
  }
  const emitted = new Set();
  return rows.flatMap(row => {
    if (row.group !== 'mods' || !totals.has(row.id)) return [row];
    if (emitted.has(row.id)) return [];
    const { ranks, unranked, unknown } = byId[row.id];
    const cap = estimates[row.id]?.max_rank;
    const counts = new Map([[0, BigInt(unranked)]]);
    let unresolved = BigInt(unknown);
    for (const { rank, quantity } of ranks) {
      if (cap != null && rank > cap) unresolved += BigInt(quantity);
      else counts.set(rank, (counts.get(rank) ?? 0n) + BigInt(quantity));
    }
    const total = totals.get(row.id);
    if ([...counts.values()].reduce((sum, n) => sum + n, unresolved) !== total) return [row];
    emitted.add(row.id);
    const entries = [...counts, [null, unresolved]].filter(([, n]) => n > 0n);
    return entries.map(([rank, quantity]) => ({
      ...row, key: JSON.stringify(['mod', row.id, rank]), rank, quantity,
      search: row.search + (rank == null ? ' rang inconnu' : ' rang ' + rank + ' r' + rank),
    }));
  });
}
