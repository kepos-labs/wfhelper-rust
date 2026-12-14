import test from 'node:test';
import assert from 'node:assert/strict';
import { compareQuote, toggleRange } from './inventoryDisplay.js';

test('price sorting keeps unavailable and expired quotes last in either direction', () => {
  const valuation = { received: 10, items: {
    a: { platinum: 10, ttl_ms: 10 }, b: { platinum: 99, ttl_ms: 5 }, c: { platinum: 5, ttl_ms: 20 },
  }};
  const sorted = order => ['x','a','b','c'].map(id => ({id}))
    .sort((a,b) => compareQuote(a,b,order,valuation,15)).map(row => row.id);
  assert.deepEqual(sorted('platinum'), ['a','c','x','b']);
  assert.deepEqual(sorted('platinum-asc'), ['c','a','x','b']);
});

test('shift selection follows the filtered order and ignores missing anchors', () => {
  const rows = ['r0','r4','r9'].map(key => ({ key }));
  const selected = toggleRange(new Set(['r9']), rows, 'r0','r9',true);
  assert.deepEqual([...selected].sort(), ['r0','r4','r9']);
  assert.deepEqual([...toggleRange(selected, rows,'r9','r4',true)], ['r0']);
  assert.deepEqual([...toggleRange(new Set(), rows,'r9','removed',true)], ['r9']);
});
