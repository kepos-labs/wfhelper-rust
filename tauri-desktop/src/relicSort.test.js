import assert from 'node:assert/strict';
import test from 'node:test';
import { compareRelicRows, relicCount, matchesRelicRefinement, sortRelicRewards } from './relicSort.js';

const eras = ['Lith', 'Meso', 'Neo', 'Axi'];
const row = (era, name, platinum) => ({ relic: { era, name }, platinum });

test('Unpriced relics follow both ascending and descending quoted prices', () => {
  const missing = row('Lith', 'Lith A2', null);
  const zero = row('Neo', 'Neo A1', 0);
  const priced = row('Meso', 'Meso A1', 6.4);
  const rows = [missing, priced, zero];
  const sort = (direction) => rows.toSorted((a, b) => compareRelicRows(a, b, 'platinum', direction, eras));
  assert.deepEqual(sort(1), [zero, priced, missing]);
  assert.deepEqual(sort(-1), [priced, zero, missing]);
});

test('Default order groups eras and compares numeric relic suffixes', () => {
  const lith2 = row('Lith', 'Lith A2', null);
  const lith10 = row('Lith', 'Lith A10', null);
  const axi = row('Axi', 'Axi A1', null);
  const rows = [axi, lith10, lith2];
  assert.deepEqual(rows.toSorted((a, b) => compareRelicRows(a, b, 'tier', 1, eras)), [lith2, lith10, axi]);
  assert.deepEqual(rows.toSorted((a, b) => compareRelicRows(a, b, 'name', 1, eras)), [axi, lith2, lith10]);
});

test('planner reward cards match the Electron common-first order without changing their source', () => {
  // WFHelper 06fa6897: e2e/relic-reward-order.spec.ts and tests/main/relicRewardOrder.test.ts.
  const rewards = [
    { name: 'Rare Drop', rarity: 'Rare', chance: 2 },
    { name: 'Uncommon A', rarity: 'Uncommon', chance: 11 },
    { name: 'Uncommon B', rarity: 'Uncommon', chance: 11 },
    { name: 'Common A', rarity: 'common', chance: 25.33 },
    { name: 'Common B', rarity: 'Common', chance: 25.33 },
    { name: 'Common C', rarity: 'Common', chance: 25.33 },
  ];
  assert.deepEqual(sortRelicRewards(rewards).map(reward => reward.name), [
    'Common A', 'Common B', 'Common C', 'Uncommon A', 'Uncommon B', 'Rare Drop',
  ]);
  assert.equal(rewards[0].name, 'Rare Drop');
  const extra = [{ name: 'Unclassified', chance: 50 }, ...rewards,
    { name: 'Common lower chance', rarity: 'Common', chance: 20 }];
  assert.deepEqual(sortRelicRewards(extra).map(reward => reward.name), [
    'Common A', 'Common B', 'Common C', 'Common lower chance',
    'Uncommon A', 'Uncommon B', 'Rare Drop', 'Unclassified',
  ]);
});

test('owned sort keeps zero copies at the selected refinement and filters by total copies', () => {
  // WFHelper 06fa6897: e2e/relic-owned-sort.spec.ts.
  const relics = [
    { name: 'Lith A1', counts: [40, 0, 0, 1] },
    { name: 'Lith B2', counts: [1, 2, 3, 9] },
    { name: 'Lith C3', counts: [10, 0, 0, 0] },
  ].map(relic => ({ ...relic, era: 'Lith', variants: [{}, {}, {}, {}] }));
  const order = (refinement, direction, threshold = 0) => relics
    .filter(relic => relicCount(relic) > threshold && matchesRelicRefinement(relic, refinement))
    .map(relic => ({ relic, count: relicCount(relic, refinement) }))
    .sort((a, b) => compareRelicRows(a, b, 'count', direction, eras))
    .map(row => row.relic.name);
  assert.deepEqual(order('owned', -1), ['Lith A1', 'Lith B2', 'Lith C3']);
  assert.deepEqual(order(3, -1), ['Lith B2', 'Lith A1', 'Lith C3']);
  assert.deepEqual(order(3, 1), ['Lith C3', 'Lith A1', 'Lith B2']);
  assert.deepEqual(order('owned', -1, 10), ['Lith A1', 'Lith B2']);
  assert.deepEqual(order(3, -1, 10), ['Lith B2', 'Lith A1']);
  assert.equal(matchesRelicRefinement({ variants: [{}, null, null, null] }, 3), false);
});
