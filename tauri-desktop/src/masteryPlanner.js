const collator = new Intl.Collator('fr-FR', { numeric: true, sensitivity: 'base' });
const sortOrders = ['xp', 'completeness', 'name'];

export function validPlannerSort(value) {
  return sortOrders.includes(value) ? value : 'xp';
}

export function selectObjectiveMaterials(rows, showCovered) {
  return showCovered ? rows : rows.filter(row => BigInt(row.missing) > 0n);
}

export function sortObjectiveMaterials(rows) {
  const priority = row => row.missing == null ? 1 : BigInt(row.missing) > 0n ? 0 : 2;
  return [...rows].sort((a, b) => {
    const rank = priority(a);
    const difference = rank - priority(b);
    if (difference) return difference;
    if (rank !== 0) return collator.compare(a.name, b.name);
    // Compare shortage fractions exactly even for inventory counts above Number.MAX_SAFE_INTEGER.
    const left = BigInt(a.missing) * BigInt(b.needed);
    const right = BigInt(b.missing) * BigInt(a.needed);
    return left === right ? 0 : left > right ? -1 : 1;
  });
}

export function objectiveMaterialCoverage(row) {
  if (row.partial || row.missing == null) return null;
  if (BigInt(row.missing) === 0n) return 100;
  return Number(BigInt(row.owned) * 100n / BigInt(row.needed));
}

export function masteryObjectiveRows(ids, collection) {
  const equipment = new Map((collection ?? []).map(row => [row.id, row]));
  return ids.map(id => equipment.get(id) ?? { id, name: id.split('/').at(-1), remaining_xp: null });
}

function compareXp(a, b) {
  return (b.remaining_xp ?? -1) - (a.remaining_xp ?? -1);
}

function withPlans(rows, readiness) {
  const plans = new Map((readiness ?? []).map(plan => [plan.id, plan]));
  return rows.map(item => ({ ...item, plan: plans.get(item.id) }));
}

export function masteryGoalSummary(rows, readiness, trusted) {
  const plans = trusted ? readiness : null;
  const items = withPlans(trusted ? rows : rows.map(item => ({ ...item, remaining_xp: null })), plans);
  items.sort((a, b) => compareXp(a, b) || collator.compare(a.name, b.name));
  return { rows: items, ready: plans ? items.filter(item => item.plan?.state === 'ready').length : null };
}

export function groupMasteryObjectives(rows, readiness, sort) {
  const order = validPlannerSort(sort);
  const items = withPlans(rows, readiness);
  items.sort((a, b) => {
    const xp = compareXp(a, b);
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
