import assert from 'node:assert/strict';
import test from 'node:test';
import { compareRelicRows } from './relicSort.js';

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
