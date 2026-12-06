import test from 'node:test';
import assert from 'node:assert/strict';
import { DEFAULT_WORLD_LAYOUT, normalizeWorldLayout, updateWorldLayout } from './worldLayout.js';

test('stored overview normalizes obsolete modules and keeps new panels available', () => {
  const saved = normalizeWorldLayout({
    order: ['fissures', 'gone', 'fissures', 'week'],
    hidden: ['cycles', 'gone'],
    wide: ['baro', 'gone', 'baro'],
  });
  assert.deepEqual(saved.order.slice(0, 3), ['fissures', 'week', 'cycles']);
  assert.deepEqual(saved.hidden, ['cycles']);
  assert.deepEqual(saved.wide, ['baro']);
  assert.deepEqual(normalizeWorldLayout(JSON.parse(JSON.stringify(saved))), saved);
});

test('moves a panel by identity and cannot hide the last visible panel', () => {
  const list = [...DEFAULT_WORLD_LAYOUT.order];
  const layout = normalizeWorldLayout({ ...DEFAULT_WORLD_LAYOUT, hidden: list.slice(1) });
  assert.equal(updateWorldLayout(layout, 'week', 'hide'), layout);
  assert.equal(updateWorldLayout(layout, 'week', 'up'), layout);
  const moved = updateWorldLayout(layout, 'week', 'down');
  assert.equal(moved.order[1], 'week');
  assert.deepEqual(moved.hidden, layout.hidden);
  assert.equal(updateWorldLayout(moved, 'week', 'width').wide.includes('week'), false);
  assert.deepEqual(normalizeWorldLayout({ hidden: list }).hidden, []);
});
