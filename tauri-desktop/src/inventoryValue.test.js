import test from 'node:test';
import assert from 'node:assert/strict';
import { inventoryValue } from './inventoryValue.js';

const rows = [
  { id: 'exact-prime', quantity: 3n, group: 'parts' },
  { id: 'another-prime', quantity: 10n, group: 'parts' },
  { id: 'missing-price', quantity: 2n, group: 'parts' },
  { id: 'ranked-mod', quantity: 1n, group: 'mods' },
  { id: 'exact-prime', quantity: 3n, group: 'sets' },
  { id: 'exact-prime', quantity: 1n, group: 'equipment', build: { kind: 'Zaw' } },
  { id: 'unlisted-same-name', quantity: 60n, group: 'parts', name: 'Same' },
];
const now = 120_000;
const estimates = {
  'exact-prime': { prime_part: true, platinum: 17.5, ducats: 15, ttl_ms: 60_000 },
  'another-prime': { prime_part: true, platinum: 4, ducats: 25, ttl_ms: 60_000 },
  'missing-price': { prime_part: true, platinum: null, ducats: null, ttl_ms: 0 },
  'ranked-mod': { prime_part: false, platinum: 12, ducats: null, ttl_ms: 60_000 },
};

test('uses exact stack IDs, omits sets and built modular gear, and labels missing prices', () => {
  const view = inventoryValue(rows, estimates, 'prime', 5, now, now);
  assert.deepEqual(view, { platinum: 53n, ducats: 45n, counted: 2, platinumUnknown: 1, ducatsUnknown: 1 });
  assert.equal(inventoryValue(rows, estimates, 'tradable', 5, now, now).platinum, 65n);
  assert.equal(inventoryValue(rows, estimates, 'prime', 5, now, now + 60_000).platinumUnknown, 3);
});

test('scales and rounds a fractional estimate without rounding the stock first', () => {
  const id = 'exact-prime';
  const tally = inventoryValue([{ id, quantity: 9007199254740993n, group: 'parts' }],
    { [id]: { prime_part: true, platinum: 1.5, ducats: 15, ttl_ms: 1 } }, 'prime', 0, 0, 0);
  assert.equal(tally.platinum, 13510798882111490n);
  assert.equal(tally.ducats, 135107988821114895n);
});

test('owned mod ranks use their own sales, never a generic price or an expired rank', () => {
  const stock = [0, 3, 5, null].map(rank => ({ id: 'm', rank, quantity: rank === 0 ? 3n : 1n, group: 'mods' }));
  const items = { m: { platinum: 99, ttl_ms: 100, ranks: {
    0: { price: 4, ttl_ms: 80 }, 5: { price: 55, ttl_ms: 30 },
  } } };
  const total = (at, min = 0) => inventoryValue(stock, items, 'tradable', min, 0, at);
  assert.equal(total(1).platinum, 67n);
  assert.equal(total(1).platinumUnknown, 2);
  assert.equal(total(1, 5).platinum, 55n);
  assert.equal(total(30).platinum, 12n);
  assert.equal(total(30).platinumUnknown, 3);
});
