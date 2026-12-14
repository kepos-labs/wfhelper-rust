export function newestFirst(rows) {
  return rows.map(row => ({ row, timestamp: Date.parse(row.date) }))
    .sort((a, b) => b.timestamp - a.timestamp).map(entry => entry.row);
}

// Only the table and its exports use these filters. Charts follow the period.
export function ledgerSelection(rows, query, type, local) {
  const term = query.trim().toLocaleLowerCase('fr');
  const matches = text => typeof text === 'string' && text.toLocaleLowerCase('fr').includes(term);
  return rows.filter(row => (!type || row.kind === type) && (
    !term || (local && matches(row.partner)) || row.items.some(item =>
      matches(item.name) || matches(item.internalName) || matches(item.marketSlug))
  ));
}
