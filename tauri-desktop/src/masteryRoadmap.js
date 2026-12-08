import { sumMasteryXp } from './masteryProjection.js';

const nameOrder = new Intl.Collator('fr-FR', { sensitivity: 'base', numeric: true });

export function validRoadmapMode(value) {
  return value === 'relics' || value === 'platinum' ? value : 'easy';
}

export function roadmapRankRequirement(required, currentRank) {
  if (!Number.isInteger(required) || required <= 0) return null;
  return { rank: required, locked: Number.isInteger(currentRank) && currentRank < required };
}

export function summarizeRoadmapRoute(rows, include = () => true) {
  if (rows == null) return null;
  const included = rows.filter(include);
  return { total: included.length, ...sumMasteryXp(included.map(row => row.xp)) };
}

export function roadmapCategories(collection, selected, ...routes) {
  const categories = new Set([selected]);
  for (const rows of routes) {
    for (const row of rows ?? []) categories.add(row.category ?? collection.get(row.id)?.category);
  }
  return [...categories].filter(Boolean).sort(nameOrder.compare);
}

export function selectRoadmap(rows, collection, category, sort) {
  const visible = rows.map(row => {
    const equipment = collection.get(row.id);
    return { ...row, category: row.category ?? equipment?.category, xp: row.xp ?? equipment?.remaining_xp };
  }).filter(row => !category || row.category === category);
  if (sort === 'xp') {
    visible.sort((a, b) => (b.xp ?? -1) - (a.xp ?? -1) || nameOrder.compare(a.name, b.name));
  }
  return visible;
}
