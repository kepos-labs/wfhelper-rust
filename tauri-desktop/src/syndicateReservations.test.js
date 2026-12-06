import assert from 'node:assert/strict';
import test from 'node:test';
import { sacrificeProtection, sacrificeReservation } from './syndicateReservations.js';

const id = '/Lotus/Types/Items/MiscItems/Forma';
const item = { id, owned: 4, count: 2 };
const format = (kind, locked, spare) => JSON.stringify([[kind, id, locked, spare]]);

test('exact item protection takes priority over the shared reserve without changing sacrifice quantities', () => {
  assert.deepEqual(sacrificeProtection(item, format('item', false, 0), '3'), { reserved: 0n, free: 4n });
  assert.deepEqual(sacrificeProtection(item, format('item', true, null), '3'), { reserved: 4n, free: 0n });
  assert.deepEqual(sacrificeProtection(item, format('set', true, null), '3'), { reserved: 3n, free: 1n });
  assert.deepEqual(sacrificeProtection({ ...item, owned: 1 }, '[]', '3'), { reserved: 1n, free: 0n });
  assert.deepEqual(sacrificeProtection(item, null, null), { reserved: 0n, free: 4n });
  assert.deepEqual(sacrificeProtection(item, null, 'invalid'), { reserved: 0n, free: 4n });
  assert.equal(sacrificeProtection({ ...item, owned: null }, null, '3'), null);
  assert.equal(sacrificeProtection({ ...item, owned: Number.MAX_SAFE_INTEGER + 1 }, null, '3'), null);
  assert.throws(() => sacrificeProtection(item, '{', '3'));
});

test('shared-objective claims are exact by ID and only shown for a complete report at the same revision', () => {
  const lines = [
    { id, needed: '3', missing: '2' },
    { id, needed: '5', missing: '3' },
    { id: id + 'Blueprint', needed: '6', missing: '0' },
  ];
  assert.deepEqual(sacrificeReservation({ revision: 'new', lines }, id, 'new'), { reserved: 3n, missing: 5n });
  assert.deepEqual(sacrificeReservation({ revision: 'new', lines: lines.slice(2) }, id, 'new'), { reserved: 0n, missing: 0n });
  assert.equal(sacrificeReservation({ revision: 'old', lines }, id, 'new'), null);
  assert.equal(sacrificeReservation({ revision: 'new', lines, incomplete: true }, id, 'new'), null);
  assert.equal(sacrificeReservation({ revision: null, lines }, id, null), null);
});
