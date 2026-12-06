export const incarnonFilters = {
  all: 'Tous',
  unlocked: 'Déverrouillés',
  adapter: 'Adaptateur disponible',
  missing: 'Manquants',
  upcoming: 'Rotation connue',
  unknown: 'Possession ou type inconnu',
};

export function validIncarnonFilter(value) {
  return Object.hasOwn(incarnonFilters, value) ? value : 'all';
}

export function incarnonStatus(row) {
  if (row.unlocked) return 'unlocked';
  if (BigInt(row.adapters) > 0n) return 'adapter';
  if (row.kind === 'Type inconnu' || row.owned === null) return 'unknown';
  return 'missing';
}

export function incarnonSummary(rows) {
  const known = rows.filter(row => row.kind !== 'Type inconnu');
  return {
    unlocked: known.filter(row => row.unlocked).length,
    total: known.length,
    unknown: known.filter(row => incarnonStatus(row) === 'unknown').length,
  };
}

export function paginateIncarnonGroups(rows, groups, limit) {
  return groups.flatMap(group => {
    const matches = rows.filter(row => row.kind === group.key);
    return matches.length ? [{ ...group, rows: matches.slice(0, limit), total: matches.length }] : [];
  });
}
