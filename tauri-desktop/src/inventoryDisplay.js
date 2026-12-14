export function saleAtRank(item, rank, received, now) {
  const sale = Number.isInteger(rank) && item?.ranks?.[rank];
  return sale?.price > 0 && now < received + sale.ttl_ms ? sale.price : null;
}

export function unitPlatinum(row, item, received, now) {
  if (row.group === 'mods' && (row.rank !== undefined || item?.ranks || item?.max_rank != null)) {
    return saleAtRank(item, row.rank, received, now);
  }
  return item?.platinum > 0 && now < received + item.ttl_ms ? item.platinum : null;
}

export function quote(row, valuation, now, field) {
  const item = !row.build && Object.hasOwn(valuation.items, row.id) && valuation.items[row.id];
  if (field === 'platinum') return unitPlatinum(row, item, valuation.received, now);
  if (!item || !(item[field] > 0)) return null;
  return item[field];
}

export function compareQuote(a, b, order, valuation, now) {
  const [field, direction] = order.split('-');
  const left = quote(a, valuation, now, field);
  const right = quote(b, valuation, now, field);
  if (left == null || right == null) return Number(left == null) - Number(right == null);
  return direction === 'asc' ? left - right : right - left;
}

export function toggleRange(keys, rows, key, anchor, shift) {
  const next = new Set(keys);
  const from = shift && anchor ? rows.findIndex(row => row.key === anchor) : -1;
  const to = rows.findIndex(row => row.key === key);
  if (to < 0) return next;
  const range = from < 0 ? [rows[to]] : rows.slice(Math.min(from, to), Math.max(from, to) + 1);
  for (const row of range) {
    if (keys.has(key)) next.delete(row.key);
    else next.add(row.key);
  }
  return next;
}
