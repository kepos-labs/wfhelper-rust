const collator = new Intl.Collator('fr-FR', { numeric: true, sensitivity: 'base' });
const sortOrders = ['xp', 'completeness', 'name'];

export function validPlannerSort(value) {
  return sortOrders.includes(value) ? value : 'xp';
}

export function selectObjectiveMaterials(rows, showCovered) {
  return showCovered ? rows : rows.filter(row => BigInt(row.missing) > 0n);
}

export function groupMasteryObjectives(rows, readiness, sort) {
  const plans = new Map((readiness ?? []).map(plan => [plan.id, plan]));
  const order = validPlannerSort(sort);
  const items = rows.map(item => ({ ...item, plan: plans.get(item.id) }));
  items.sort((a, b) => {
    const xp = (b.remaining_xp ?? -1) - (a.remaining_xp ?? -1);
    const completeness = (b.plan?.completeness ?? -1) - (a.plan?.completeness ?? -1);
    const name = collator.compare(a.name, b.name);
    if (order === 'name') return name;
    if (order === 'completeness') return completeness || xp || name;
    return xp || name;
  });
  return {
    ready: items.filter(item => item.plan?.state === 'ready'),
    remaining: items.filter(item => item.plan?.state !== 'ready'),
  };
}
