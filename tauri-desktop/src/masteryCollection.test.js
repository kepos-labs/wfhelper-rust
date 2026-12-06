import { deepEqual, equal } from 'node:assert/strict';
import test from 'node:test';
import { collectionStatus, matchesEquipmentAvailability, matchesFoundryState, sortMasteryCollection, summarizeCollection } from './masteryCollection.js';

test('historical progress, unranked ownership and unknown evidence remain distinct', () => {
  const rows = [
    { category: 'Warframes', mastered: true, owned: false, credited: 30 },
    { category: 'Warframes', mastered: false, owned: true, credited: null, gilding: true },
    { category: 'Warframes', mastered: false, owned: false, credited: 15 },
    { category: 'Warframes', mastered: false, owned: false, credited: null },
    { category: 'Warframes', mastered: false, owned: null, credited: null },
    { category: 'Mêlée', mastered: false, owned: null, credited: null },
  ];
  deepEqual(rows.map(collectionStatus), ['mastered', 'progress', 'progress', 'untracked', 'untracked', 'untracked']);
  const summary = summarizeCollection(rows, true);
  deepEqual(summary.overall, { total: 6, mastered: 1, progress: 2, untracked: 3 });
  deepEqual(summary.groups.get('Warframes'), { total: 5, mastered: 1, progress: 2, untracked: 2 });
  deepEqual(summary.groups.get('Mêlée'), { total: 1, mastered: 0, progress: 0, untracked: 1 });
});

test('no accepted inventory yields no fabricated progress or completion denominator', () => {
  equal(summarizeCollection([{ category: 'Warframes' }], false), null);
});

test('foundry filters distinguish ready jobs, immediately buildable equipment and unknown data', () => {
  equal(matchesFoundryState('buildable', 'claimable', true), false);
  equal(matchesFoundryState('claimable', 'claimable', true), true);
  equal(matchesFoundryState('waiting', 'buildable', true), false);
  equal(matchesFoundryState('building', 'not-ready', true), true);
  equal(matchesFoundryState(undefined, 'not-ready', false), false);
  equal(matchesFoundryState(undefined, 'all', false), true);
});

test('Prime and vault filters combine without treating missing vault data as availability', () => {
  equal(matchesEquipmentAvailability({ prime: true, vaulted: false }, 'prime', 'unvaulted'), true);
  equal(matchesEquipmentAvailability({ prime: true, vaulted: true }, 'regular', 'vaulted'), false);
  equal(matchesEquipmentAvailability({ prime: true, vaulted: null }, 'prime', 'unvaulted'), false);
  equal(matchesEquipmentAvailability({ prime: false, vaulted: null }, 'regular', 'all'), true);
  equal(matchesEquipmentAvailability(undefined, 'prime', 'all'), false);
  equal(matchesEquipmentAvailability(undefined, 'all', 'all'), true);
});

test('collection sorting distinguishes measured zero from unknown and uses the set component tally', () => {
  const rows = [
    { id: 'a', name: 'Alpha' },
    { id: 'b', name: 'Bêta', parts_owned: 2 },
    { id: 'c', name: 'Gamma', parts_owned: 0 },
  ];
  const collection = new Map([
    ['a', { parts_owned: 3, remaining_xp: null }],
    ['b', { parts_owned: 1, remaining_xp: 0 }],
    ['c', { remaining_xp: 3000 }],
  ]);
  deepEqual(sortMasteryCollection(rows, 'parts', collection).map(row => row.id), ['a', 'b', 'c']);
  deepEqual(sortMasteryCollection(rows, 'xp', collection).map(row => row.id), ['c', 'b', 'a']);
  deepEqual(rows.map(row => row.id), ['a', 'b', 'c']);
});
