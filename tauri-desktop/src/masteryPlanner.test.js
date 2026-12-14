import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { groupMasteryObjectives, selectObjectiveMaterials, validPlannerSort, masteryObjectiveRows, masteryGoalSummary, objectiveMaterialCoverage, sortObjectiveMaterials } from './masteryPlanner.js';

test('ready objectives stay separate and missing or unknown inputs cannot outrank observed completion', () => {
  const rows = [
    { id: 'weak', name: 'Faible', remaining_xp: 9000 },
    { id: 'ready', name: 'Prêt', remaining_xp: 100 },
    { id: 'part', name: 'Partiel', remaining_xp: 6000 },
    { id: 'unknown', name: 'Inconnu', remaining_xp: null },
  ];
  const readiness = [
    { id: 'ready', state: 'ready', completeness: 1 },
    { id: 'weak', state: 'materials', completeness: 0.1 },
    { id: 'part', state: 'materials', completeness: 0.5 },
  ];
  const byParts = groupMasteryObjectives(rows, readiness, 'completeness');
  deepEqual(byParts.ready.map(item => item.id), ['ready']);
  deepEqual(byParts.remaining.map(item => item.id), ['part', 'weak', 'unknown']);
  deepEqual(groupMasteryObjectives(rows, readiness, 'xp').remaining.map(item => item.id), ['weak', 'part', 'unknown']);
  equal(validPlannerSort('replaced-key'), 'xp');
  equal(groupMasteryObjectives(rows, null, 'xp').ready.length, 0);
});

test('shopping list defaults to deficits without losing exact quantities for covered rows', () => {
  const rows = [
    { id: '/Lotus/A', missing: '0' },
    { id: '/Lotus/B', missing: '9007199254740993' },
  ];
  deepEqual(selectObjectiveMaterials(rows, false), [rows[1]]);
  deepEqual(selectObjectiveMaterials(rows, true), rows);
  equal(selectObjectiveMaterials(rows, false)[0].missing, '9007199254740993');
});

test('shared needs sort by missing share and keep incomplete credit data distinct from covered stock', () => {
  const rows = [
    { id: 'covered', name: 'Plastides', needed: '10', owned: '100', missing: '0' },
    { id: 'slightly-less', name: 'A', needed: '9007199254740993', owned: '4503599627370497', missing: '4503599627370496' },
    { id: 'exact-half', name: 'B', needed: '9007199254740992', owned: '4503599627370496', missing: '4503599627370496' },
    { id: 'credits', name: 'Crédits', needed: '1000', owned: '800', missing: '200', partial: true },
    { id: 'unknown', name: 'Inconnu', needed: '1000', owned: null, missing: null },
  ];
  deepEqual(sortObjectiveMaterials(rows).map(row => row.id), ['exact-half', 'slightly-less', 'credits', 'unknown', 'covered']);
  deepEqual(rows.map(objectiveMaterialCoverage), [100, 50, 50, null, null]);
});

test('dashboard ranks exact pins globally by remaining XP and retains missing or untrusted progress', () => {
  const pins = ['/Lotus/A', '/Lotus/B', '/Lotus/Missing'];
  const equipment = [
    { id: '/Lotus/B', name: 'Same label', remaining_xp: 9000 },
    { id: '/Lotus/A', name: 'Same label', remaining_xp: 3000 },
    { id: '/Lotus/Other', name: 'Same label', remaining_xp: 12000 },
  ];
  const plans = [{ id: '/Lotus/A', state: 'ready' }, { id: '/Lotus/B', state: 'materials' }];
  const rows = masteryObjectiveRows(pins, equipment);
  deepEqual(rows.map(row => [row.id, row.remaining_xp]), [
    ['/Lotus/A', 3000], ['/Lotus/B', 9000], ['/Lotus/Missing', null],
  ]);
  const widget = masteryGoalSummary(rows, plans, true);
  deepEqual(widget.rows.map(row => row.id), ['/Lotus/B', '/Lotus/A', '/Lotus/Missing']);
  equal(widget.ready, 1);
  equal(widget.rows[1].plan.state, 'ready');
  equal(masteryGoalSummary(rows, plans, false).ready, null);
  deepEqual(masteryGoalSummary(rows, plans, false).rows.map(row => row.remaining_xp), [null, null, null]);
});
