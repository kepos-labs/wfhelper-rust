import test from 'node:test';
import assert from 'node:assert/strict';
import { choice, readView, saveView } from './viewPreferences.js';
import { rivenPreferences } from './rivenPreferences.js';
import { matchesRivenGrades } from './rivenFilters.js';

test('veiled cards stay visible when a saved view includes grade and attribute filters', () => {
  const saved = { category: 'Fusil', sort: 'grade', grade: 'B', attributeGrade: 'A+', statSign: 'bonus' };
  const hidden = rivenPreferences('veiled', saved);
  assert.ok(matchesRivenGrades({ attributes: [] }, hidden.grade, hidden.attributeGrade));
  assert.equal(hidden.statSign, '');
  assert.equal(hidden.sort, 'grade');
  assert.deepEqual(rivenPreferences('unveiled', saved), saved);
  assert.equal(rivenPreferences('all', { sort: 'obsolete', category: 12 }).sort, 'name');
});

test('missing, corrupt or blocked storage cannot break the view on startup', t => {
  const prior = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  t.after(() => {
    if (prior) Object.defineProperty(globalThis, 'localStorage', prior);
    else delete globalThis.localStorage;
  });
  const store = new Map();
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, value: {
    getItem: key => store.get(key), setItem: (key, value) => store.set(key, value),
  } });
  saveView('stats', { period: 90 });
  saveView('trades', { period: 'lastYear' });
  assert.equal(readView('stats').period, 90);
  assert.equal(choice(readView('trades').period, ['all', 30, 90], 30), 30);
  for (const bad of ['{', 'null', '[]', '1']) {
    store.set([...store.keys()][0], bad);
    assert.deepEqual(readView('stats'), {});
  }
  Object.defineProperty(globalThis, 'localStorage', { configurable: true, get() { throw Error('blocked'); } });
  assert.deepEqual(readView('foundry'), {});
  assert.doesNotThrow(() => saveView('foundry', { tab: 'Recettes' }));
});
