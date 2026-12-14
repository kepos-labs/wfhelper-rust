import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { matchesProfitTakerFilters } from './profitTakerFilters.js';

test('filtering by recorded players keeps unknown squad size separate from solo', () => {
  const rows = [
    { id: 'one', squad_size: 1 },
    { id: 'two', squad_size: 2 },
    { id: 'three', squad_size: 3 },
    { id: 'four', squad_size: 4 },
    { id: 'unknown', squad_size: null },
    { id: 'legacy' },
  ];
  const matchingIds = (size) => rows.filter(row => matchesProfitTakerFilters(row, size, 'all')).map(row => row.id);
  assert.deepEqual(matchingIds('1'), ['one']);
  assert.deepEqual(matchingIds('2'), ['two']);
  assert.deepEqual(matchingIds('3'), ['three']);
  assert.deepEqual(matchingIds('4'), ['four']);
  assert.deepEqual(matchingIds('unknown'), ['unknown', 'legacy']);
  assert.deepEqual(matchingIds('all'), rows.map(row => row.id));
});

test('recorded squad size and status combine without treating invalid timing as eligible', () => {
  const rows = [
    { id: 'valid-solo', squad_size: 1, complete: true, timings: { exclusion: null } },
    { id: 'valid-duo', squad_size: 2, complete: true, timings: { exclusion: null } },
    { id: 'invalid-duo', squad_size: 2, complete: true, timings: { exclusion: 'Chronométrage incomplet ou incohérent' } },
    { id: 'bugged-duo', squad_size: 2, complete: true, bugged: true, timings: { exclusion: 'Incident signalé' } },
    { id: 'aborted-duo', squad_size: 2, complete: true, aborted: true, timings: { exclusion: 'Abandonnée' } },
    { id: 'legacy-duo', squad_size: 2, complete: null, timings: { exclusion: 'Incomplète' } },
  ];
  const matchingDuoIds = (status) => rows.filter(row => matchesProfitTakerFilters(row, '2', status)).map(row => row.id);
  assert.deepEqual(matchingDuoIds('eligible'), ['valid-duo']);
  assert.deepEqual(matchingDuoIds('bugged'), ['bugged-duo']);
  assert.deepEqual(matchingDuoIds('incomplete'), ['aborted-duo', 'legacy-duo']);
});

test('legacy rows stay visible and explicit duplicates can be listed but never enter the eligible cohort', () => {
  const clean = { squad_size: 1, complete: true, timings: { exclusion: null } };
  const duplicate = { ...clean, duplicate: true };
  assert.equal(matchesProfitTakerFilters(clean, '1', 'eligible'), true);
  assert.equal(matchesProfitTakerFilters(duplicate, '1', 'all'), false);
  assert.equal(matchesProfitTakerFilters(duplicate, '1', 'all', true), true);
  assert.equal(matchesProfitTakerFilters(duplicate, '1', 'eligible', true), false);
  assert.equal(matchesProfitTakerFilters(duplicate, '2', 'all', true), false);
});
