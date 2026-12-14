import test from 'node:test';
import assert from 'node:assert/strict';
import { sourceRelic } from './relicSource.js';

test('a late wiki table supersedes the fallback without assigning ambiguous prices', () => {
  const planner = { variants: [{ rewards: [
    { name: 'Part', item_id: '/Lotus/A', chance: 4 },
    { name: 'Part', item_id: '/Lotus/B', chance: 2 },
    { name: 'Blueprint', item_id: '/Lotus/C', chance: 5, owned: 9 },
  ] }] };
  const initial = sourceRelic('Lith S1 Relic', {}, null, planner);
  assert.equal(initial.variants[0].rewards[2].owned, null);
  assert.equal(initial.variants[0].rewards[2].item_id, '/Lotus/C');
  const tables = { Intact: [{ item: 'Part', chance: 10 }, { item: 'Part', chance: 2 }] };
  const final = sourceRelic('Lith S1 Relic', tables, null, planner);
  assert.deepEqual(final.variants[0].rewards[0], { name: 'Part', chance: 10 });
  assert.equal(final.variants[0].rewards[1].item_id, '/Lotus/B');
  assert.equal(final.variants[3], null);
});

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
