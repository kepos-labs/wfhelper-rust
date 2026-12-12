import test from 'node:test';
import assert from 'node:assert/strict';
import { sourceRelic } from './relicSource.js';

test('a different inventory can supply relic metadata but never its stock or goal status', () => {
  const known = { name: 'Châssis', item_id: '/Lotus/Chassis', chance: 2, owned: 4, goal_missing: 2, mastery_missing: 1 };
  const planner = { vaulted: false, counts: [1, 0, 0, 0], variants: [null, null, null, { rewards: [known] }] };
  const tables = { Radiant: [{ item: 'Châssis', chance: 10 }] };
  const result = sourceRelic('Lith S1 Relic', tables, [0, 0, 0, 3], planner);
  assert.deepEqual(result.counts, [0, 0, 0, 3]);
  assert.equal(result.vaulted, false);
  assert.deepEqual(result.variants[3].rewards, [
    { ...known, chance: 10, owned: null, goal_missing: null, mastery_missing: null },
  ]);
  const current = sourceRelic('Lith S1 Relic', tables, null, planner, true);
  assert.deepEqual(current.counts, planner.counts);
  assert.deepEqual(current.variants[3].rewards, [{ ...known, chance: 10 }]);
});
