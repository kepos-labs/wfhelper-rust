import test from 'node:test';
import assert from 'node:assert/strict';
import { availableBaroWishes } from './baroWishlistAlerts.js';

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
