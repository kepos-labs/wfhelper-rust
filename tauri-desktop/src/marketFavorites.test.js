import assert from 'node:assert/strict';
import test from 'node:test';
import { evaluatedMarketAlert, favoriteKey, marketAlert, marketFavorites } from './marketFavorites.js';

test('favorites restore distinct rank zero and exact variant shortcuts, deduplicating only identical contracts', () => {
  const base = { slug: 'test_relic', name: 'Test' };
  const options = marketFavorites([base, { ...base, rank: 0 }, { ...base, subtype: 'radiant' }, base]);
  assert.deepEqual(options.map((item) => [item.rank, item.subtype]), [[null, null], [0, null], [null, 'radiant']]);
  assert.equal(new Set(options.map(favoriteKey)).size, 3);
});

test('stored entries with unsafe slugs or invalid filters are not opened', () => {
  assert.deepEqual(marketFavorites([
    { slug: '../test', name: 'Test' }, { slug: 'test', name: 'Test', subtype: 'radiant?rank=4' },
    { slug: 'test', name: 'Test', rank: '0' }, { slug: 'test', name: 'Test', rank: 101 },
  ]), []);
});

test('purchases use the lowest sale offer per unit and compare exact fractions', () => {
  const offers = { sell: [{ platinum: 10, per_trade: 1, quantity: 1 }, { platinum: 25, per_trade: 3, quantity: 3 }] };
  assert.equal(evaluatedMarketAlert(offers, marketAlert('buy', '8.33')).met, false);
  assert.equal(evaluatedMarketAlert(offers, marketAlert('buy', '8.34')).order.platinum, 25);
  assert.equal(evaluatedMarketAlert(offers, marketAlert('buy', '8.34')).met, true);
});

test('a sell alert uses buy orders and sees no price if that side has no available lot', () => {
  const offers = { sell: [{ platinum: 30, per_trade: 1, quantity: 1 }], buy: [{ platinum: 2, per_trade: 2, quantity: 1 }] };
  assert.equal(evaluatedMarketAlert(offers, marketAlert('sell', '10')), null);
  offers.buy.push({ platinum: 20, per_trade: 2, quantity: 2 });
  assert.equal(evaluatedMarketAlert(offers, marketAlert('sell', '10')).met, true);
  assert.equal(marketAlert('sell', '0'), null);
  assert.equal(marketAlert('sell', '3.001'), null);
});
