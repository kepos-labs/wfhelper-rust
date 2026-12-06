import assert from 'node:assert/strict';
import test from 'node:test';
import { replaySacrificeRecipe } from './syndicateRecipeRefresh.js';

const root = (id, children = [], missing = '0') => ({ id, children, needed: '3', missing, recipe_product_id: id });
const step = (id, rootId, path) => ({
  tree: { root: root(rootId) },
  request: { id },
  transition: path ? { nodePath: path, quantityField: 'missing' } : null,
  branches: {},
});

test('replays a selected recipe at the new quantity, preserving a deferred branch', async () => {
  const first = step('sacrifice', 'result', ['result', 'ore']);
  first.branches['["result","ore"]'] = { open: true, product: 'ore', children: [root('metal')] };
  const calls = [];
  const result = await replaySacrificeRecipe([first, step('ore', 'ore')], '2', async (id, quantity) => {
    calls.push([id, quantity]);
    return { root: id === 'sacrifice' ? root('result', [root('ore', [], '1')]) : root('ore', [root('metal')]) };
  });
  assert.deepEqual(calls, [['sacrifice', '2'], ['ore', '1']]);
  assert.equal(result.length, 2);
  assert.equal(result[1].quantity, '1');
  assert.equal(result[0].branches['["result","ore"]'].children[0].id, 'metal');
});

test('drops a nested recipe whose component is now covered, without replaying the old quantity', async () => {
  const calls = [];
  const result = await replaySacrificeRecipe([step('sacrifice', 'result', ['result', 'ore']), step('ore', 'ore')], '2',
    async (id, quantity) => {
      calls.push([id, quantity]);
      return { root: root('result', [root('ore')]) };
    });
  assert.deepEqual(calls, [['sacrifice', '2']]);
  assert.equal(result.length, 1);
});
