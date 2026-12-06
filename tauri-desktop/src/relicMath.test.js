import assert from 'node:assert/strict';
import test from 'node:test';
import { ducatsPerPlat, expectedValue, rewardChance, rewardValueBreakdown } from './relicMath.js';

test('uses the maximum reward value among the squad draws', () => {
  const drops = [{ chance: 90, ducats: 15 }, { chance: 10, ducats: 100 }];
  const value = (reward) => reward.ducats;
  assert.equal(expectedValue(drops, 1, value), 23.5);
  assert.ok(Math.abs(expectedValue(drops, 4, value) - 44.2315) < 1e-10);
  assert.ok(Math.abs(rewardChance(10, 4) - 34.39) < 1e-10);
});

test('keeps incomplete tables and unknown quotes out of relic valuations', () => {
  const value = (reward) => reward.platinum;
  assert.equal(expectedValue([{ chance: 76, platinum: 10 }], 1, value), null);
  assert.equal(expectedValue([{ chance: 90, platinum: 0 }, { chance: 10 }], 1, value), null);
  assert.equal(expectedValue([{ chance: 100, platinum: 0 }], 1, value), 0);
  assert.equal(ducatsPerPlat(10, 0), null);
});

test('assigns the best squad rewards independently for platines and ducats', () => {
  const drops = [
    { chance: 60, platinum: 10, ducats: 15 },
    { chance: 10, platinum: 2, ducats: 100 },
    { chance: 30, platinum: 10, ducats: 45 },
  ];
  const platinum = rewardValueBreakdown(drops, 2, reward => reward.platinum);
  const ducats = rewardValueBreakdown(drops, 2, reward => reward.ducats);
  const round = (value) => Math.round(value * 100) / 100;
  assert.deepEqual(platinum.contributions.map(round), [6.6, 0.02, 3.3]);
  assert.deepEqual(ducats.contributions.map(round), [5.4, 19, 20.25]);
  assert.equal(round(platinum.total), 9.92);
  assert.equal(round(ducats.total), 44.65);
});

test('keeps known solo contributions while an incomplete quote blocks squad ranking', () => {
  const drops = [{ chance: 60, platinum: 0 }, { chance: 30, platinum: 10 }, { chance: 10 }];
  const readValue = reward => reward.platinum;
  assert.deepEqual(rewardValueBreakdown(drops, 1, readValue), {
    total: null, contributions: [0, 3, null],
  });
  assert.deepEqual(rewardValueBreakdown(drops, 2, readValue), {
    total: null, contributions: [null, null, null],
  });
});
