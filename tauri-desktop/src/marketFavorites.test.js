import assert from 'node:assert/strict';
import test from 'node:test';
import { evaluatedMarketAlert, favoriteKey, marketAlert, marketFavorites, marketAlertRows, marketAlertObservation, MARKET_OBSERVATION_TTL } from './marketFavorites.js';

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

test('dashboard ranks exact current alerts without treating another variant or stale price as a hit', () => {
  const sh = { slug: 'test_relic', name: 'Test' };
  const favorites = marketFavorites([
    { ...sh, subtype: 'radiant', alert: { side: 'buy', price: '9' } },
    { ...sh, subtype: 'intact', alert: { side: 'buy', price: '9' } },
    { ...sh, rank: 0, alert: { side: 'sell', price: '8' } },
    { slug: 'unwatched', name: 'Not an alert' },
  ]);
  const now = 60 * 60_000;
  const quote = { sell: [{ platinum: 17, per_trade: 2, quantity: 2, player: 'source-name' }] };
  const observed = new Map([
    [favoriteKey(favorites[0]), marketAlertObservation(quote, now - 100)],
    [favoriteKey(favorites[2]), { date: now - MARKET_OBSERVATION_TTL, book: { buy: [{ platinum: 20, per_trade: 2, quantity: 2 }] } }],
  ]);
  const list = marketAlertRows(favorites, observed, now);
  assert.deepEqual(list.map(({ item, status }) => [item.subtype, item.rank, status]), [
    ['radiant', null, 'hit'], [null, 0, 'stale'], ['intact', null, 'unchecked'],
  ]);
  assert.deepEqual(list[0].order, { platinum: 17, per_trade: 2, quantity: 2 });
  assert.equal(list[1].order, null);
  const updated = [{ ...favorites[0], alert: { side: 'buy', price: '7' } }];
  assert.equal(marketAlertRows(updated, observed, now)[0].status, 'miss');
});
