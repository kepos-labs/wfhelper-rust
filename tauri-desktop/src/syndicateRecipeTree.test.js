import assert from 'node:assert/strict';
import test from 'node:test';
import { filterExpandedRecipeChildren, filterRecipeTree, summarizeRecipeTree } from './syndicateRecipeTree.js';

const row = (id, needed, owned, options = {}) => ({
  id, name: id, needed: String(needed), owned: String(owned),
  missing: String(Math.max(0, needed - owned)), children: [], ...options,
});
const root = row('Result', 1, 0, {
  output: '1', credits: '1000', seconds: '60', children: [
    row('Reusable', 1, 0, { is_blueprint: true, reusable: true }),
    row('Part', 3, 3, { output: '2', credits: '50', seconds: '20', children: [
      row('Reusable', 1, 0, { is_blueprint: true, reusable: true }),
      row('Ore', 4, 6),
    ] }),
    row('Other', 1, 1, { output: '1', credits: '100', seconds: '40', children: [
      row('Ore', 4, 6),
      row('Missing', 1, 0),
    ] }),
    row('Owned', 1, 1),
  ],
});

test('filters hide blueprints and finished branches but keep an owned branch with a missing descendant', () => {
  const tree = filterRecipeTree(root, { hideBlueprints: true, hideCompleted: true });
  assert.deepEqual(tree.children.map(node => node.id), ['Other']);
  assert.deepEqual(tree.children[0].children.map(node => node.id), ['Missing']);
  assert.equal(root.children.length, 4);
});

test('recap counts recipe batches and shares observed stock across repeated material requirements', () => {
  const result = summarizeRecipeTree(root);
  assert.equal(result.credits, 1200n);
  assert.equal(result.minSeconds, 100n);
  assert.equal(result.maxSeconds, 140n);
  assert.deepEqual(result.blueprints.map(item => [item.name, item.missing]), [['Reusable', 1n]]);
  assert.deepEqual(result.materials.map(item => [item.name, item.missing]), [['Ore', 2n], ['Missing', 1n]]);
  assert.equal(summarizeRecipeTree({ ...root, seconds: null, credits: null }).minSeconds, null);
});

test('a stopped dependency leaves total cost and duration unknown', () => {
  const tree = row('Result', 1, 0, { output: '1', credits: '1000', seconds: '60', children: [
    row('Interrupted', 1, 0, { truncated: true, output: '1', credits: '100', seconds: '50' }),
    row('Ore', 2, 1),
  ] });
  const result = summarizeRecipeTree(tree);
  assert.equal(result.credits, null);
  assert.equal(result.minSeconds, null);
  assert.equal(result.maxSeconds, null);
  assert.deepEqual(result.materials.map(item => [item.id, item.missing]), [['Ore', 1n]]);
});

test('filtering leaves no expansion on hidden branches and hides completed deferred ingredients', () => {
  const filters = { hideBlueprints: true, hideCompleted: true };
  const blueprint = row('Hidden blueprint', 1, 0, { is_blueprint: true });
  const stock = row('Owned', 2, 2);
  const missing = row('Missing', 2, 1);
  assert.equal(filterRecipeTree(row('Root', 1, 1, { children: [blueprint] }), filters), null);
  assert.deepEqual(filterExpandedRecipeChildren([blueprint, stock, missing], filters).map(node => node.id), ['Missing']);
  const hidden = filterRecipeTree(row('Root', 1, 0, { children: [row('Part', 1, 0, { children: [stock] })] }), filters);
  assert.equal(hidden.children[0].childrenHidden, true);
});
