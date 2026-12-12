const nameOrder = new Intl.Collator('fr-FR', { sensitivity: 'base' });
const price = value => Number.isFinite(value) && value > 0 ? value : null;

export function estimateMasteryPlatinum(item, quotes) {
  if (item.resources?.length) return null;
  if (item.direct) {
    const cost = price(quotes.get(item.id));
    return cost == null ? null : { cost, purchase: 'equipment' };
  }
  if (!item.parts.length) return null;
  let partsCost = 0;
  for (const part of item.parts) {
    const unit = price(quotes.get(part.id));
    if (unit == null || !Number.isSafeInteger(part.missing) || part.missing <= 0) return null;
    partsCost += unit * part.missing;
  }
  if (price(partsCost) == null) return null;
  const setPrice = price(quotes.get(item.id));
  const buySet = setPrice != null && setPrice < partsCost;
  return { cost: buySet ? setPrice : partsCost, partsCost, setPrice, purchase: buySet ? 'set' : 'parts' };
}

export function selectMasteryQuoteIds(rows, quotes, limit = 16) {
  const selected = new Set();
  for (const item of rows) {
    const needed = [...new Set([...item.parts.map(part => part.id), item.id])]
      .filter(id => !quotes.has(id) && !selected.has(id));
    if (selected.size + needed.length > limit) continue;
    for (const id of needed) selected.add(id);
    if (selected.size === limit) break;
  }
  return [...selected];
}

export function rankMasteryPlatinum(rows, quotes, sort) {
  return rows.map(item => {
    const estimate = estimateMasteryPlatinum(item, quotes);
    const efficiency = estimate && Number.isSafeInteger(item.xp) && item.xp > 0 ? item.xp / estimate.cost : null;
    return { ...item, estimate, efficiency };
  }).sort((a, b) => {
    const byCost = (a.estimate?.cost ?? Infinity) - (b.estimate?.cost ?? Infinity);
    const byEfficiency = (b.efficiency ?? -1) - (a.efficiency ?? -1);
    const byXp = (b.xp ?? -1) - (a.xp ?? -1);
    const byName = nameOrder.compare(a.name, b.name);
    if (sort === 'cost') return byCost || byEfficiency || byName;
    if (sort === 'xp') return byXp || byCost || byName;
    if (sort === 'name') return byName;
    return byEfficiency || byCost || byName;
  });
}
