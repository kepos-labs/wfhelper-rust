import test from 'node:test';
import assert from 'node:assert/strict';
import { availableBaroWishes, BARO_WISHES_KEY, changeBaroWish } from './baroWishlistAlerts.js';

test('Baro alerts only once per wished ID in an active visit, including wishes added mid-visit', () => {
  const x = { id: '/Lotus/A', name: 'Arcane' };
  const y = { id: '/Lotus/B', name: 'Arcane' };
  const visit = { start: 5, end: 15, inventory: [x, x, y] };
  const wishes = { [x.id]: { quantity: 3 } };
  assert.deepEqual(availableBaroWishes(visit, wishes, 4), []);
  assert.deepEqual(availableBaroWishes(visit, wishes, 5), [x]);
  assert.deepEqual(availableBaroWishes(visit, wishes, 15), []);
  const seen = { start: 5, ids: [x.id] };
  assert.deepEqual(availableBaroWishes(visit, wishes, 7, seen), []);
  const expanded = { ...wishes, [y.id]: { quantity: 1 } };
  assert.deepEqual(availableBaroWishes(visit, expanded, 8, seen), [y]);
  assert.deepEqual(availableBaroWishes({ ...visit, start: 20, end: 30 }, wishes, 20, seen), [x]);
});

test('edits from a stale window preserve unrelated wishes saved by another window', () => {
  const values = new Map();
  const storage = {
    getItem: key => values.get(key),
    setItem: (key, value) => values.set(key, value),
  };
  const arcane = { id: '/Lotus/A', name: 'Arcane' };
  const relic = { id: '/Lotus/B', name: 'Relique' };
  const stale = {};
  assert.equal(changeBaroWish(storage, stale, arcane, 1).persisted, true);
  assert.equal(changeBaroWish(storage, stale, relic, 2).persisted, true);
  assert.deepEqual(JSON.parse(values.get(BARO_WISHES_KEY)), {
    [arcane.id]: { name: arcane.name, quantity: 1 },
    [relic.id]: { name: relic.name, quantity: 2 },
  });
  assert.equal(changeBaroWish(storage, stale, arcane, 0).persisted, true);
  assert.deepEqual(JSON.parse(values.get(BARO_WISHES_KEY)), {
    [relic.id]: { name: relic.name, quantity: 2 },
  });
});
