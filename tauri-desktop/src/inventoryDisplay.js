export function quote(row, valuation, now, field) {
  const item = !row.build && Object.hasOwn(valuation.items, row.id) && valuation.items[row.id];
  if (!item || !(item[field] > 0)) return null;
  if (field === 'platinum' && !(now < valuation.received + item.ttl_ms)) return null;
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
