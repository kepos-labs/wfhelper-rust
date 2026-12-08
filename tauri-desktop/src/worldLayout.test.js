import test from 'node:test';
import assert from 'node:assert/strict';
import {
  DEFAULT_WORLD_LAYOUT, WORLD_LAYOUT_PRESETS, normalizeWorldLayout, normalizeWorldPresets,
  normalizeWorldLayouts, planWorldOverview, saveWorldPreset, updateWorldLayout,
} from './worldLayout.js';

test('stored overview normalizes obsolete modules and keeps new panels available', () => {
  const saved = normalizeWorldLayout({
    order: ['fissures', 'gone', 'fissures', 'week'],
    hidden: ['cycles', 'gone'],
    wide: ['baro', 'gone', 'baro'],
  });
  assert.deepEqual(saved.order.slice(0, 3), ['fissures', 'week', 'cycles']);
  assert.deepEqual(saved.hidden, ['cycles']);
  assert.deepEqual(saved.wide, ['baro']);
  assert.deepEqual(normalizeWorldLayout(JSON.parse(JSON.stringify(saved))), saved);
});

test('both widths migrate the legacy arrangement and a named preset preserves their independent changes', () => {
  const legacy = { order: ['baro', 'cycles'], hidden: ['fissures'] };
  const migrated = normalizeWorldLayouts(legacy);
  assert.deepEqual(migrated.narrow, normalizeWorldLayout(legacy));
  assert.deepEqual(migrated.wide, normalizeWorldLayout(legacy));
  const both = {
    narrow: updateWorldLayout(migrated.narrow, 'baro', 'hide'),
    wide: updateWorldLayout(migrated.wide, 'cycles', 'right'),
  };
  const saved = saveWorldPreset([], 'Deux largeurs', both);
  const reopened = normalizeWorldPresets(JSON.parse(JSON.stringify(saved)))[0].layout;
  assert.deepEqual(reopened.narrow.hidden, ['fissures', 'baro']);
  assert.deepEqual(reopened.wide.hidden, ['fissures']);
  assert.equal(reopened.wide.columns.cycles, 2);
  assert.equal(reopened.narrow.columns.cycles, undefined);
  assert.deepEqual(normalizeWorldLayouts({ narrow: legacy, wide: false }).wide, DEFAULT_WORLD_LAYOUT);
});

test('named presets preserve layout snapshots and refuse implicit overwrite', () => {
  const customized = updateWorldLayout(DEFAULT_WORLD_LAYOUT, 'fissures', 'hide');
  const presets = saveWorldPreset([], '  Mon farming  ', customized);
  assert.equal(presets[0].name, 'Mon farming');
  assert.deepEqual(presets[0].layout.wide.hidden, ['fissures']);
  assert.equal(saveWorldPreset(presets, 'mon farming', DEFAULT_WORLD_LAYOUT), null);
  const replaced = saveWorldPreset(presets, 'mon farming', DEFAULT_WORLD_LAYOUT, true);
  assert.equal(replaced.length, 1);
  assert.deepEqual(replaced[0].layout.narrow.hidden, []);
  assert.deepEqual(normalizeWorldPresets(JSON.parse(JSON.stringify(presets))), presets);
  assert.deepEqual(normalizeWorldPresets([{ name: 'bizarre', layout: false }]), []);
});

test('legacy layouts keep separated invasions adjacent to and hidden with their old panel', () => {
  const saved = normalizeWorldLayout({ order: ['week', 'activities', 'cycles'], hidden: ['activities'] });
  assert.deepEqual(saved.order.slice(0, 3), ['week', 'invasions', 'cycles']);
  assert.deepEqual(saved.hidden, ['invasions']);
  assert.deepEqual(updateWorldLayout(saved, 'invasions', 'hide').hidden, []);
  assert.doesNotThrow(() => normalizeWorldLayout({ order: ['activities'], hidden: {} }));
});

test('all upstream names are represented and destinations agree with their purpose', () => {
  assert.deepEqual(WORLD_LAYOUT_PRESETS.map(row => row.id), [
    'compactTrader', 'dailyChecklist', 'relicFarmer', 'masteryFocus', 'runAnalyst',
  ]);
  assert.equal(WORLD_LAYOUT_PRESETS.find(row => row.id === 'relicFarmer').layout.order[0], 'fissures');
  assert.equal(WORLD_LAYOUT_PRESETS.find(row => row.id === 'masteryFocus').layout.order[0], 'circuit');
  assert.equal(WORLD_LAYOUT_PRESETS.find(row => row.id === 'dailyChecklist').layout.order[0], 'resets');
});

test('moves a panel by identity and cannot hide the last visible panel', () => {
  const list = [...DEFAULT_WORLD_LAYOUT.order];
  const layout = normalizeWorldLayout({ ...DEFAULT_WORLD_LAYOUT, hidden: list.slice(1) });
  assert.equal(updateWorldLayout(layout, 'week', 'hide'), layout);
  assert.equal(updateWorldLayout(layout, 'week', 'up'), layout);
  const moved = updateWorldLayout(layout, 'week', 'down');
  assert.equal(moved.order[1], 'week');
  assert.deepEqual(moved.hidden, layout.hidden);
  assert.equal(updateWorldLayout(moved, 'week', 'width').wide.includes('week'), false);
  assert.deepEqual(normalizeWorldLayout({ hidden: list }).hidden, []);
});

test('a panel retains its chosen column across presets and reload without moving other panels', () => {
  const left = updateWorldLayout(DEFAULT_WORLD_LAYOUT, 'cycles', 'left');
  const right = updateWorldLayout(left, 'baro', 'right');
  assert.deepEqual(right.columns, { ...DEFAULT_WORLD_LAYOUT.columns, baro: 2 });
  assert(!right.wide.includes('baro'));
  assert.deepEqual(right.order, DEFAULT_WORLD_LAYOUT.order);
  const saved = saveWorldPreset([], 'Deux colonnes', right)[0].layout.wide;
  assert.deepEqual(normalizeWorldLayout(JSON.parse(JSON.stringify(saved))), right);
  assert.deepEqual(updateWorldLayout(right, 'baro', 'auto').columns, DEFAULT_WORLD_LAYOUT.columns);
  assert.deepEqual(normalizeWorldLayout({
    order: DEFAULT_WORLD_LAYOUT.order, columns: { cycles: 99, invalid: 2 },
  }).columns, {});
});

test('overview keeps independent columns and the same panel order on narrow windows', () => {
  const layout = normalizeWorldLayout(null);
  const left = ['cycles', 'resets', 'resurgence', 'circuit', 'teshin', 'fissures'];
  const right = ['fissure-alerts', 'invasions', 'darvo', 'vendors', 'nightwave'];
  assert.deepEqual(planWorldOverview(layout, layout.order, true), [
    { id: 'week' }, { id: 'cycles', columns: [left, right] }, { id: 'baro' }, { id: 'bounties' },
  ]);
  assert.deepEqual(planWorldOverview(layout, layout.order, false).map(row => row.id), [
    'week', ...left, ...right, 'baro', 'bounties',
  ]);
  const available = layout.order.filter(id => id !== 'darvo');
  assert.deepEqual(planWorldOverview(layout, available, true)[1].columns[0], left);
});
