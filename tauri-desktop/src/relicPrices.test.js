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

test('reopening a cached relic does not replace the market timestamp with the lookup time', () => {
  const sale = 1710000000000;
  const now = sale + 600000;
  const response = { prices: { part: 13, forma: 0 }, observed_at: { part: sale }, from_snapshot: true };
  const quotes = mergeQuotes({}, response, now);
  assert.equal(readQuotes(quotes, ['part', 'forma'], now).observed, new Date(sale).toLocaleString('fr-FR'));
  assert.equal(readQuotes(quotes, ['part'], now + 300000).observed, null);
  const missing = mergeQuotes({}, { ...response, observed_at: {} }, now);
  assert.equal(readQuotes(missing, ['part'], now).observed, null);
});

test('a bulk sale shares the inventory lifetime while live offers still expire at five minutes', () => {
  const started = 1710000000000;
  const response = { prices: { part: 17.5, unknown: null }, ttl_ms: { part: 3600000, unknown: 3600000 } };
  const bulk = mergeQuotes({}, { ...response, from_snapshot: true }, started);
  const live = mergeQuotes({}, response, started);
  assert.equal(readQuotes(bulk, ['part'], started + 3599999).prices.part, 17.5);
  assert.equal(readQuotes(bulk, ['part'], started + 3600000).complete, false);
  assert.equal(readQuotes(live, ['part'], started + 300000).complete, false);
  assert.equal(bulk.unknown.expires, started + 300000);
});
