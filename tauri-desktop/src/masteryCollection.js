export function collectionStatus(row) {
  if (row.mastered) return 'mastered';
  return row.owned === true || (row.credited ?? 0) > 0 ? 'progress' : 'untracked';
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
