import test from 'node:test';
import assert from 'node:assert/strict';
import { mergeQuotes, readQuotes } from './relicPrices.js';

test('one expiring price invalidates the valuation without losing ducats or a measured zero', () => {
  const entries = mergeQuotes({}, { prices: { part: 17.5, forma: 0 }, ducats: { part: 45 },
    from_snapshot: true, ttl_ms: { part: 1000 } }, 500);
  const ids = ['part', 'forma'];
  assert.equal(readQuotes(entries, ids, 1499).complete, true);
  const stale = readQuotes(entries, ids, 1500);
  assert.equal(stale.complete, false);
  assert.deepEqual(stale.prices, { forma: 0 });
  assert.equal(stale.ducats.part, 45);
  const fresh = mergeQuotes(entries, { prices: { part: 12 }, ducats: { part: 45 } }, 1600);
  assert.equal(readQuotes(fresh, ids, 1600).prices.part, 12);
  assert.deepEqual(readQuotes(fresh, ids, 301600).prices, {});
});
