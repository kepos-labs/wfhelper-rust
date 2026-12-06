import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { groupMasteryObjectives, selectObjectiveMaterials, validPlannerSort } from './masteryPlanner.js';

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
