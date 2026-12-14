import test from 'node:test';
import assert from 'node:assert/strict';
import {
  arbitrationSearch, filterArbitrations, readArbitrationPreferences, removeArbitrationPreset,
  saveArbitrationPreset, toggleArbitrationNode,
} from './arbitrationFilters.js';

const now = 15 * 3_600_000;
const catalog = [
  { epochMs: now, nodeId: 'SolNode1', node: 'Éris (Défense)', mission: 'Defense', faction: 'Infested' },
  { epochMs: now + 3_600_000, nodeId: 'SolNode2', node: 'Hydron (Sedna)', mission: 'Defense', faction: 'Grineer' },
  { epochMs: now + 7_200_000, nodeId: 'SolNode3', node: 'Hydron (Pluto)', mission: 'Survival', faction: 'Corpus' },
  { epochMs: now - 3_600_000, nodeId: 'SolNode1', node: 'Éris (Défense)', mission: 'Defense', faction: 'Infested' },
];

test('multi-node selection preserves all versus none and joins independent filters', () => {
  const filters = { days: 7, nodes: null, query: '', mission: '', faction: '', favoritesOnly: false };
  assert.equal(filterArbitrations(catalog, filters, [], now).length, 3);
  assert.deepEqual(filterArbitrations(catalog, { ...filters, nodes: [] }, [], now), []);
  const selected = toggleArbitrationNode(null, 'SolNode3', catalog.map(row => row.nodeId));
  assert.deepEqual(selected, ['SolNode1', 'SolNode2']);
  assert.deepEqual(
    filterArbitrations(catalog, { ...filters, nodes: selected, query: 'eris defense' }, [], now),
    [catalog[0]],
  );
  assert.deepEqual(
    filterArbitrations(catalog, { ...filters, nodes: selected, favoritesOnly: true }, ['SolNode1', 'SolNode3'], now),
    [catalog[0]],
  );
});

test('arbitration search finds alternate node names and retains full names and qualifiers', () => {
  const rows = [...catalog, {
    epochMs: now + 10_800_000, nodeId: 'SolNode4', node: 'Îles d’Éris',
    mission: 'Survival', faction: 'Corpus',
  }];
  const filters = { days: 7, nodes: null, query: '', mission: '', faction: '', favoritesOnly: false };
  const search = query => filterArbitrations(rows, { ...filters, query }, [], now);
  assert.deepEqual(search('Hydron, Iles d’Éris'), [rows[1], rows[2], rows[4]]);
  assert.deepEqual(search('Hydron eris'), [rows[0], rows[1], rows[2], rows[4]]);
  assert.deepEqual(search('Iles d’Éris'), [rows[4]], 'A full node name keeps its constituent words together');
  assert.deepEqual(search('Hydron defense'), [rows[1]], 'A mission qualifier narrows matched nodes');
  assert.deepEqual(search('Hydron, absent'), [rows[1], rows[2]]);
  assert.deepEqual(arbitrationSearch(rows, 'Hydron, absent').unknown, ['absent']);
  assert.deepEqual(search('inconnu seulement'), []);
});

test('preferences migrate legacy single-node presets, preserve empty sets, and remove only the chosen preset', () => {
  const legacy = [
    { name: 'Mes défenses', query: '', mission: 'Defense', faction: '', node: 'SolNode2', days: 14 },
    { name: 'Tous', query: '', mission: '', faction: '', node: '', days: 7 },
    { name: 'Invalid', node: '../oops!', days: 7 },
  ];
  const settings = readArbitrationPreferences([], legacy);
  assert.deepEqual(settings.presets[0].nodes, ['SolNode2']);
  assert.equal(settings.presets[1].nodes, null);
  assert.equal(settings.presets.length, 2);
  const filters = { ...settings.filters, nodes: [], favoritesOnly: true };
  const presets = saveArbitrationPreset(settings.presets, 'Rien', filters);
  const restored = readArbitrationPreferences({ filters, presets, favorites: ['SolNode2', 'SolNode2', '!'] }, legacy);
  assert.deepEqual(restored.filters.nodes, []);
  assert.deepEqual(restored.favorites, ['SolNode2']);
  assert.equal(restored.presets.find(row => row.name === 'Rien').favoritesOnly, true);
  assert.equal(removeArbitrationPreset(restored.presets, 'Rien').length, 2);
  assert.deepEqual(readArbitrationPreferences({ presets: [] }, legacy).presets, []);
});

test('a full preset list never silently evicts another selection on save', () => {
  const presets = Array.from({ length: 100 }, (_, i) => ({ name: 'Rotation ' + i, days: 7 }));
  assert.deepEqual(saveArbitrationPreset(presets, 'Nouveau', { days: 14 }), presets);
  const updated = saveArbitrationPreset(presets, 'rotation 1', { days: 14 });
  assert.equal(updated.length, 100);
  assert.equal(updated.find(row => row.name === 'rotation 1').days, 14);
  assert.ok(updated.some(row => row.name === 'Rotation 0'));
});
