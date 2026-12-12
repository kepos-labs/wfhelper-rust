import assert from 'node:assert/strict';
import test from 'node:test';
import { dashboardLayoutForPreset, dashboardSpans, normalizeDashboardLayouts, planDashboardColumns, updateDashboardLayout } from './dashboardLayout.js';

test('new dashboards follow the ten Electron widgets while existing foundry goals stay visible', () => {
  const fresh = normalizeDashboardLayouts(null).wide;
  assert.deepEqual(fresh.order.filter(id => !fresh.hidden.includes(id)), [
    'cycles', 'fissures', 'foundry', 'marketAlerts', 'masteryGoals', 'baro', 'inventoryValue', 'trades', 'mission', 'arbitration',
  ]);
  const saved = normalizeDashboardLayouts({ order: ['goals', 'cycles'], hidden: [] });
  assert.equal(saved.wide.order[0], 'goals');
  assert(!saved.wide.hidden.includes('goals'));
});

test('legacy saved layouts migrate order and hidden widgets while keeping two independent size profiles', () => {
  const layouts = normalizeDashboardLayouts({ order: ['fissures', 'old', 'fissures'], hidden: ['cycles', 'old'] });
  assert.equal(layouts.narrow.order[0], 'fissures');
  assert.deepEqual(layouts.narrow.hidden, ['cycles']);
  assert.deepEqual(layouts.wide.hidden, ['cycles']);
  const edited = { ...layouts, wide: updateDashboardLayout(layouts.wide, 'fissures', 'full') };
  assert.equal(edited.wide.spans.fissures, 'full');
  assert.equal(edited.narrow.spans.fissures, 1);
  assert.deepEqual(normalizeDashboardLayouts(JSON.parse(JSON.stringify(edited))), edited);
});

test('width restrictions reject invalid values and presets restore legal defaults', () => {
  assert.deepEqual(dashboardSpans('arbitration'), [2, 'full']);
  const layouts = normalizeDashboardLayouts({ wide: {
    order: ['cycles', 'fissures'], hidden: [], spans: { cycles: 2, fissures: '2', arbitration: 1 },
  } });
  assert.deepEqual([layouts.wide.spans.cycles, layouts.wide.spans.fissures, layouts.wide.spans.arbitration], [2, 1, 'full']);
  assert.equal(updateDashboardLayout(layouts.wide, 'arbitration', 1), layouts.wide);
  assert.equal(updateDashboardLayout(layouts.wide, 'arbitration', 2).spans.arbitration, 2);
  const preset = dashboardLayoutForPreset('relics');
  assert.equal(preset.order[0], 'fissures');
  assert(preset.hidden.includes('marketAlerts'));
  assert.equal(preset.spans.cycles, 1);
});

test('wide placement groups consecutive widgets around wide rows and keeps the selected column after reload', () => {
  const layouts = normalizeDashboardLayouts({ wide: {
    order: ['cycles', 'fissures', 'baro', 'foundry', 'goals'],
    spans: { foundry: 2 },
    columns: { cycles: 1, baro: 0, foundry: 1, goals: '0' },
  } });
  assert.deepEqual(layouts.wide.columns, { cycles: 1, baro: 0 });
  assert.deepEqual(planDashboardColumns(layouts.wide).slice(0, 2), [
    { id: 'cycles', columns: [['baro'], ['cycles', 'fissures']] },
    { id: 'foundry', full: true },
  ]);
  const edited = updateDashboardLayout(layouts.wide, 'fissures', 'left');
  assert.equal(edited.columns.fissures, 0);
  assert.equal(layouts.narrow.columns.fissures, undefined);
  const expanded = updateDashboardLayout(edited, 'fissures', 'full');
  assert.equal(normalizeDashboardLayouts({ wide: expanded }).wide.columns.fissures, undefined);
  assert.deepEqual(normalizeDashboardLayouts(JSON.parse(JSON.stringify({ ...layouts, wide: edited }))).wide, edited);
});
