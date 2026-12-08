export function collectionStatus(row) {
  if (row.mastered) return 'mastered';
  return row.owned != null || (row.credited ?? 0) > 0 ? 'progress' : 'untracked';
}

export function matchesCollectionStatus(row, filter, historyAvailable) {
  if (filter === 'all') return true;
  if (!row) return false;
  const status = collectionStatus(row);
  if (filter === 'history') return row.owned === false;
  if (filter === 'owned') return row.owned === true && !row.mastered;
  if (filter === 'missing') return historyAvailable && status === 'untracked';
  return status === filter;
}

export const foundryCollectionLabels = {
  claimable: 'À récupérer',
  buildable: 'Fabricable',
  building: 'En fabrication',
  waiting: 'En attente de composants',
  'craft-parts': 'Composants à fabriquer',
};

export function matchesFoundryState(state, filter, available) {
  if (filter === 'all') return true;
  if (!available) return false;
  if (filter === 'not-ready') return state !== 'claimable' && state !== 'buildable';
  return state === filter;
}

export function matchesEquipmentAvailability(equipment, prime, vault) {
  if (prime === 'prime' && equipment?.prime !== true) return false;
  if (prime === 'regular' && equipment?.prime !== false) return false;
  if (vault === 'vaulted' && equipment?.vaulted !== true) return false;
  if (vault === 'unvaulted' && equipment?.vaulted !== false) return false;
  return true;
}

const nameOrder = new Intl.Collator('fr-FR', { numeric: true, sensitivity: 'base' });

export function sortMasteryCollection(rows, sort, equipment = new Map(), quotes = new Map(), reverse = false) {
  const score = row => {
    if (sort === 'platinum') return validCollectionPrice(quotes.get(row.id));
    const item = equipment.get(row.id) ?? row;
    if (sort === 'parts') return row.parts_owned ?? item.parts_owned;
    if (sort === 'xp') return item.remaining_xp;
    if (sort === 'rank') return item.credited;
    if (sort === 'owned') return item.owned == null ? null : Number(item.owned);
    return null;
  };
  return [...rows].sort((a, b) => {
    const aScore = score(a);
    const bScore = score(b);
    if (aScore == null && bScore != null) return 1;
    if (bScore == null && aScore != null) return -1;
    const direction = reverse ? -1 : 1;
    const scoreOrder = ((bScore ?? 0) - (aScore ?? 0)) * direction;
    return scoreOrder || nameOrder.compare(a.name, b.name) * (sort === 'name' ? direction : 1);
  });
}

export function validCollectionPrice(value) {
  return Number.isFinite(value) && value > 0 ? value : null;
}

export function collectionQuoteBatch(rows, quotes, refresh = false) {
  const ids = new Set(rows.map(row => row.id).filter(id => id.startsWith('/Lotus/') && id.length <= 240
    && (refresh || !quotes.has(id))));
  return [...ids].slice(0, 16);
}

export function summarizeCollection(rows, observed) {
  if (!observed) return null;
  const empty = () => ({ total: 0, mastered: 0, progress: 0, untracked: 0 });
  const overall = empty();
  const groups = new Map();
  for (const row of rows) {
    if (!groups.has(row.category)) groups.set(row.category, empty());
    const category = groups.get(row.category);
    const status = collectionStatus(row);
    category[status]++;
    overall[status]++;
    category.total++;
    overall.total++;
  }
  return { overall, groups };
}
