export function collectionStatus(row) {
  if (row.mastered) return 'mastered';
  return row.owned === true || (row.credited ?? 0) > 0 ? 'progress' : 'untracked';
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
