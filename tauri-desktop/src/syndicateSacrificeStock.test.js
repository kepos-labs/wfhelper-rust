import assert from 'node:assert/strict';
import test from 'node:test';
import { resolveSacrificeStock } from './syndicateSacrificeStock.js';

const original = { id: 'Forma', owned: 1, count: 2 };
const selected = { item: original, tag: 'arbiters', level: 0 };
const snapshot = {
  revision: 'new',
  rows: [{ tag: 'arbiters', steps: [{ level: 0, items: [{ ...original, owned: 3, count: 1 }] }] }],
};

test('an open sacrifice takes stock and quantity from the matching rank of a newer accepted snapshot', () => {
  assert.deepEqual(resolveSacrificeStock(selected, snapshot, [], false), {
    item: { ...original, owned: 3, count: 1 }, fresh: true,
  });
  assert.deepEqual(resolveSacrificeStock(selected, snapshot, [], true), {
    item: { ...original, owned: 3, count: 1 }, fresh: false,
  });
});

test('a removed rank keeps its prior requirement but cannot show it as confirmed', () => {
  assert.deepEqual(resolveSacrificeStock(selected, { ...snapshot, rows: [] }, [{ ...original, owned: 4 }], false), {
    item: original, fresh: false,
  });
});
