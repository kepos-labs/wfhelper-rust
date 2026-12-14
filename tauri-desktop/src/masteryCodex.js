const collator = new Intl.Collator('fr-FR', { sensitivity: 'base' });
const leaderSuffix = /(?:#leader|AgentLeader|AvatarLeader|LeaderAvatar|Leader)$/i;

function alias(id, leafOnly = false) {
  const stripped = id.replace(leaderSuffix, '').replace(/(?:Avatar|Agent|Deco)$/i, '');
  const name = leafOnly ? stripped.split('/').at(-1) : stripped.replace(/\/Avatars\//ig, '/');
  return name.toLowerCase() + (leaderSuffix.test(id) ? ':eximus' : '');
}

function lookup(rows, leafOnly) {
  const index = new Map();
  for (const row of rows) {
    const key = alias(row.id, leafOnly);
    if (!index.has(key)) index.set(key, []);
    index.get(key).push(row.id);
  }
  return index;
}

export function mergeProfileScans(rows, profile) {
  if (profile == null) return rows;
  const exact = new Set(rows.map(row => row.id));
  const byPath = lookup(rows, false);
  const byLeaf = lookup(rows, true);
  const counts = new Map();
  const uncertain = new Set();
  const appended = [];
  for (const [type, scans] of profile) {
    const path = alias(type);
    const leaf = alias(type, true);
    const matches = exact.has(type) ? [type] : byPath.get(path) ?? byLeaf.get(leaf) ?? [];
    if (matches.length === 1) {
      const [match] = matches;
      counts.set(match, Math.max(counts.get(match) ?? 0, scans));
      continue;
    }
    for (const possible of matches) uncertain.add(possible);
    const name = type.split('/').at(-1).replace(leaderSuffix, '').replace(/(?:Avatar|Agent)$/i, '')
      .replace(/([a-z])([A-Z])/g, '$1 $2') + (leaderSuffix.test(type) ? ' Eximus' : '');
    appended.push({ id: type, name, faction: null, required: null, scans, planets: [] });
  }
  return [
    ...rows.map(row => ({
      ...row,
      // Like Electron, a loaded profile starts unreported entries at zero.
      // Never carry local counts across profiles or resolve an ambiguous alias.
      scans: counts.get(row.id) ?? (uncertain.has(row.id) ? null : 0),
    })),
    ...appended,
  ];
}

export function scanProgress(row) {
  return row.scans == null || row.required == null || row.required <= 0
    ? null : Math.min(1, row.scans / row.required);
}

export function selectCodexRows(rows, { faction = '', filter = 'all', query = '', sort = 'name', incomplete = false } = {}) {
  const fold = text => text.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
  const term = fold(query.trim());
  const filtered = rows.filter(row => {
    const progress = scanProgress(row);
    if (faction && (row.faction ?? 'unknown') !== faction) return false;
    if ((incomplete || filter === 'incomplete') && (progress == null || progress === 1)) return false;
    if (filter === 'complete' && progress !== 1) return false;
    if (filter === 'observed' && row.scans == null) return false;
    return !term || [row.name, row.id, ...row.planets].some(text => fold(text ?? '').includes(term));
  });
  return filtered.sort((a, b) => {
    if (sort === 'scans') {
      const difference = (b.scans ?? -1) - (a.scans ?? -1);
      if (difference) return difference;
    } else if (sort === 'progress') {
      const difference = (scanProgress(b) ?? -1) - (scanProgress(a) ?? -1);
      if (difference) return difference;
    }
    return collator.compare(a.name, b.name);
  });
}
