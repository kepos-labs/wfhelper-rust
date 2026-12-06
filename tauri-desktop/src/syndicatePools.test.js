import assert from 'node:assert/strict';
import test from 'node:test';
import { dailyPools, estimateAdditionalDays } from './syndicatePools.js';

test('reads one observed balance for a shared bin and keeps independent bins separate', () => {
  const rows = [
    { tag: 'A', name: 'Arbiters', dailyBin: 'NORMAL', daily: 8000 },
    { tag: 'B', name: 'Suda', dailyBin: 'NORMAL', daily: 8000 },
    { tag: 'C', name: 'Entrati', dailyBin: 'ENTRATI', daily: 0 },
    { tag: 'D', name: 'Cavia', dailyBin: 'CAVIA', daily: null },
  ];
  assert.deepEqual(dailyPools(rows, 26000), [
    { id: 'NORMAL', tags: ['A', 'B'], names: ['Arbiters', 'Suda'], remaining: 8000, used: 18000 },
    { id: 'ENTRATI', tags: ['C'], names: ['Entrati'], remaining: 0, used: 26000 },
    { id: 'CAVIA', tags: ['D'], names: ['Cavia'], remaining: null, used: null },
  ]);
});

test('missing or inconsistent balances produce an estimate range, never a false zero', () => {
  const rows = [
    { tag: 'A', name: 'Arbiters', dailyBin: 'NORMAL', daily: 8000 },
    { tag: 'B', name: 'Suda', dailyBin: 'NORMAL', daily: 12000 },
  ];
  assert.equal(dailyPools(rows, 26000)[0].remaining, null);
  assert.equal(dailyPools([{ ...rows[0], daily: 26001 }], 26000)[0].remaining, null);
  assert.deepEqual(estimateAdditionalDays(40000, 8000, 26000), [2, 2]);
  assert.deepEqual(estimateAdditionalDays(40000, null, 26000), [1, 2]);
  assert.deepEqual(estimateAdditionalDays(10000, 0, 26000), [1, 1]);
  assert.deepEqual(estimateAdditionalDays(10000, 15000, 26000), [0, 0]);
  assert.equal(estimateAdditionalDays(10000, null, 0), null);
});

test('preserves reported balances when an export omits the mastery rank', () => {
  const [unconfirmed] = dailyPools([
    { tag: 'A', name: 'Arbiters', dailyBin: 'NORMAL', daily: 20000 },
    { tag: 'B', name: 'Suda', dailyBin: 'NORMAL', daily: 20000 },
  ], null);
  assert.equal(unconfirmed.remaining, 20000);
  assert.equal(unconfirmed.used, null);
  assert.deepEqual(estimateAdditionalDays(15000, unconfirmed.remaining, null), [0, 0]);
  assert.deepEqual(estimateAdditionalDays(40000, unconfirmed.remaining, null), [1, 1]);
});

test('uses the base reputation cap only as a conservative fallback when mastery rank is absent', () => {
  const [shared, independent] = dailyPools([
    { tag: 'A', name: 'Arbiters', dailyBin: 'NORMAL', daily: 10000 },
    { tag: 'B', name: 'Suda', dailyBin: 'NORMAL', daily: 10000 },
    { tag: 'C', name: 'Entrati', dailyBin: 'ENTRATI', daily: 0 },
  ], null);
  assert.deepEqual(estimateAdditionalDays(15000, shared.remaining, null), [1, 1]);
  assert.deepEqual(estimateAdditionalDays(20000, independent.remaining, null), [1, 2]);
  assert.deepEqual(estimateAdditionalDays(0, null, null), [0, 0]);
  assert.deepEqual(estimateAdditionalDays(40000, null, null), [0, 3]);
  assert.deepEqual(estimateAdditionalDays(10000, null, null), [0, 1]);
});
