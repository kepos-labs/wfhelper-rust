export const ARBITRATION_HOUR = 3_600_000;
export const ARBITRATION_DAYS = [7, 14, 30, 60];

const collator = new Intl.Collator('fr-FR', { sensitivity: 'base' });
const nodeId = /^[a-z0-9_./:-]{2,120}$/i;
const text = (value, limit) => typeof value === 'string' ? value.trim().slice(0, limit) : '';
const normalize = (value) => (value ?? '').normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();

function nodeList(value) {
  return Array.isArray(value) ? [...new Set(value.filter(id => typeof id === 'string' && nodeId.test(id)))].slice(0, 1000) : [];
}

function normalizeFilters(value) {
  const legacyNode = text(value?.node, 120);
  return {
    days: ARBITRATION_DAYS.includes(value?.days) ? value.days : 7,
    query: text(value?.query, 160),
    mission: text(value?.mission, 120),
    faction: text(value?.faction, 120),
    nodes: Array.isArray(value?.nodes) ? nodeList(value.nodes) : legacyNode ? [legacyNode] : null,
    favoritesOnly: value?.favoritesOnly === true,
  };
}

export function readArbitrationPreferences(value, legacy) {
  const source = Array.isArray(value?.presets) ? value.presets : Array.isArray(legacy) ? legacy : [];
  const presets = new Map();
  for (const row of source.slice(0, 100)) {
    const name = text(row?.name, 60);
    if (!name || !ARBITRATION_DAYS.includes(row.days)
      || (row.node && (typeof row.node !== 'string' || !nodeId.test(row.node)))) continue;
    presets.set(name.toLowerCase(), { name, ...normalizeFilters(row) });
  }
  return {
    filters: normalizeFilters(value?.filters),
    favorites: nodeList(value?.favorites),
    presets: [...presets.values()].sort((a, b) => collator.compare(a.name, b.name)),
  };
}

export function toggleArbitrationNode(selection, id, catalogIds) {
  const nodes = new Set(selection ?? catalogIds);
  if (nodes.has(id)) nodes.delete(id);
  else nodes.add(id);
  return [...nodes];
}

export function filterArbitrations(catalog, filters, favorites, now) {
  const terms = normalize(filters.query).split(/[\s,]+/).filter(Boolean);
  const nodes = filters.nodes === null ? null : new Set(filters.nodes);
  const starred = new Set(favorites);
  const horizon = now + filters.days * 24 * ARBITRATION_HOUR;
  return catalog.filter(row => row.epochMs + ARBITRATION_HOUR > now && row.epochMs <= horizon
    && (!nodes || nodes.has(row.nodeId))
    && (!filters.favoritesOnly || starred.has(row.nodeId))
    && (!filters.mission || row.mission === filters.mission)
    && (!filters.faction || row.faction === filters.faction)
    && (!terms.length || terms.every(term => normalize(
      [row.node, row.nodeId, row.mission, row.faction].join(' '),
    ).includes(term))));
}

export function saveArbitrationPreset(presets, name, filters) {
  const saved = text(name, 60);
  if (!saved) return presets;
  return [
    ...presets.filter(item => item.name.toLowerCase() !== saved.toLowerCase()),
    { name: saved, ...normalizeFilters(filters) },
  ].slice(-100).sort((a, b) => collator.compare(a.name, b.name));
}

export function removeArbitrationPreset(presets, name) {
  return presets.filter(item => item.name !== name);
}
