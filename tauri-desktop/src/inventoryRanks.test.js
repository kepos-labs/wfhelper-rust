import test from 'node:test';
import assert from 'node:assert/strict';
import { rankedRows } from './inventoryRanks.js';

const mod = { id: 'm', group: 'mods', category: 'Upgrades', quantity: 3n, search: 'mod' };
const pile = { ...mod, category: 'RawUpgrades', quantity: 9007199254740993n };
const stock = {
  Upgrades: { m: { ranks: [{rank: 0, quantity: '1'}, {rank: 3, quantity: '1'}], unranked: '0', unknown: '1' } },
  RawUpgrades: { m: { ranks: [], unranked: String(pile.quantity), unknown: '0' } },
};

test('raw stacks merge with explicit rank zero once and keep unknown copies separate', () => {
  const rows = rankedRows([mod, pile], stock, {});
  assert.deepEqual(rows.map(row => [row.rank, row.quantity]), [[0, pile.quantity + 1n], [3, 1n], [null, 1n]]);
  assert.deepEqual(rankedRows([pile, mod], stock, {}).map(row => row.key), rows.map(row => row.key));
  assert.equal(mod.quantity, 3n);
});

test('a filtered stack never inherits the whole stock, and impossible ranks remain unknown', () => {
  const filtered = rows => rankedRows(rows, stock, {}).map(row => [row.rank, row.quantity]);
  assert.deepEqual(filtered([pile]), [[0, pile.quantity]]);
  assert.deepEqual(filtered([mod]), [[0, 1n], [3, 1n], [null, 1n]]);
  const stale = { ...mod, quantity: 4n };
  assert.deepEqual(rankedRows([stale, pile], stock, {}), [stale, pile]);
  const rows = rankedRows([pile, mod], stock, { m: { max_rank: 2 } });
  assert.deepEqual(rows.map(row => row.rank), [0, null]);
  assert.equal(rows[1].quantity, 2n);
});

test('an explicit inventory cap applies offline and takes precedence over market data', () => {
  const data = { Upgrades: { m: { ...stock.Upgrades.m, max_rank: 3 } } };
  for (const estimates of [{}, { m: { max_rank: 2 } }]) {
    const rows = rankedRows([mod], data, estimates);
    assert.deepEqual(rows.map(row => [row.rank, row.maxRank]), [[0, 3], [3, 3], [null, 3]]);
  }
});
