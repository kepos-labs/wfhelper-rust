export const ARBITRATION_HOUR = 3_600_000;
export const ARBITRATION_DAYS = [7, 14, 30, 60];
export const ARBITRATION_DEFAULT_DAYS = 30;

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
    days: ARBITRATION_DAYS.includes(value?.days) ? value.days : ARBITRATION_DEFAULT_DAYS,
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

export function arbitrationSearch(catalog, query) {
  const clauses = normalize(query).split(',').map(part => part.trim()).filter(Boolean);
  if (!clauses.length) return { nodes: null, unknown: [] };
  const entries = [...new Map(catalog.map(row => [row.nodeId, {
    id: row.nodeId,
    node: normalize(row.node),
    idText: normalize(row.nodeId),
    qualifiers: [normalize(row.mission), normalize(row.faction)],
  }])).values()];
  const unknown = new Set();
  const matchNode = (entry, term) => entry.node.includes(term) || entry.idText.includes(term);
  const matchField = (entry, term) => entry.qualifiers.some(field => field.includes(term));
  const matches = clauses.map(clause => {
    const entire = entries.filter(entry => matchNode(entry, clause) || matchField(entry, clause));
    if (entire.length) return entire;

    const terms = clause.split(/\s+/);
    const qualifiers = terms.filter(term => entries.some(entry => matchField(entry, term)));
    const nodes = terms.filter(term => !qualifiers.includes(term)
      && entries.some(entry => matchNode(entry, term)));
    for (const term of terms) {
      if (!nodes.includes(term) && !qualifiers.includes(term)) unknown.add(term);
    }
    if (!nodes.length && !qualifiers.length) return [];
    return entries.filter(entry => (!nodes.length || nodes.some(term => matchNode(entry, term)))
      && qualifiers.every(term => matchField(entry, term)));
  });
  return {
    nodes: new Set(matches.flat().map(entry => entry.id)),
    unknown: [...unknown],
  };
}

export function filterArbitrations(catalog, filters, favorites, now, search = arbitrationSearch(catalog, filters.query)) {
  const nodes = filters.nodes === null ? null : new Set(filters.nodes);
  const starred = new Set(favorites);
  const horizon = now + filters.days * 24 * ARBITRATION_HOUR;
  return catalog.filter(row => row.epochMs + ARBITRATION_HOUR > now && row.epochMs <= horizon
    && (!nodes || nodes.has(row.nodeId))
    && (!filters.favoritesOnly || starred.has(row.nodeId))
    && (!filters.mission || row.mission === filters.mission)
    && (!filters.faction || row.faction === filters.faction)
    && (search.nodes === null || search.nodes.has(row.nodeId)));
}

export function saveArbitrationPreset(presets, name, filters) {
  const saved = text(name, 60);
  if (!saved) return presets;
  const others = presets.filter(item => item.name.toLowerCase() !== saved.toLowerCase());
  if (others.length >= 100) return presets;
  return [
    ...others,
    { name: saved, ...normalizeFilters(filters) },
  ].sort((a, b) => collator.compare(a.name, b.name));
}

export function removeArbitrationPreset(presets, name) {
  return presets.filter(item => item.name !== name);
}
