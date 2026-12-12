import test from 'node:test';
import assert from 'node:assert/strict';
import { rankedRows } from './inventoryRanks.js';

const mod = { id: 'm', group: 'mods', category: 'Upgrades', quantity: 3n, search: 'mod' };
const pile = { ...mod, category: 'RawUpgrades', quantity: 9007199254740993n };
const stock = { m: { ranks: [{rank: 0, quantity: '1'}, {rank: 3, quantity: '1'}],
  unranked: String(pile.quantity), unknown: '1' } };

test('raw stacks merge with explicit rank zero once and keep unknown copies separate', () => {
  const rows = rankedRows([mod, pile], stock, {});
  assert.deepEqual(rows.map(row => [row.rank, row.quantity]), [[0, pile.quantity + 1n], [3, 1n], [null, 1n]]);
  assert.deepEqual(rankedRows([pile, mod], stock, {}).map(row => row.key), rows.map(row => row.key));
  assert.equal(mod.quantity, 3n);
});

test('a filtered stack never inherits the whole stock, and impossible ranks remain unknown', () => {
  assert.deepEqual(rankedRows([pile], stock, {}), [pile]);
  const rows = rankedRows([pile, mod], stock, { m: { max_rank: 2 } });
  assert.deepEqual(rows.map(row => row.rank), [0, null]);
  assert.equal(rows[1].quantity, 2n);
});
