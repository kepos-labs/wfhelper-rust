import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { simulateSale } from './marketSimulation.js';

const offer = (platinum, per_trade = 1, status = 'ingame') => ({
  platinum, per_trade, status, quantity: Math.max(4, per_trade),
});

test('compares active listings by unit price and prices a complete lot', () => {
  const listings = [offer(1, 1, 'offline'), offer(40, 4), offer(12)];
  assert.deepEqual(simulateSale({ listings, available: 5n, quantity: 3 }), { price: 30, reason: null });
  assert.deepEqual(simulateSale({ listings, available: 5n, quantity: 3, strategy: 'minus-one' }),
    { price: 27, reason: null });
});

test('keeps discounts bounded by available depth and maximum drop', () => {
  const options = { available: 3n, quantity: 1, current: 200 };
  assert.deepEqual(simulateSale({ ...options, listings: [offer(90)] }), { price: 200, reason: 'depth' });
  assert.deepEqual(simulateSale({ ...options, listings: [offer(90), offer(95), offer(100)] }),
    { price: 170, reason: 'max-drop' });
});

test('requires confirmed stock and a public price reference', () => {
  const options = { listings: [offer(15)], quantity: 3 };
  assert.deepEqual(simulateSale({ ...options, available: null }), { price: null, reason: 'unknown-stock' });
  assert.deepEqual(simulateSale({ ...options, available: 2n }), { price: null, reason: 'insufficient-stock' });
  assert.deepEqual(simulateSale({ ...options, available: 3n, listings: [] }), { price: null, reason: 'missing-price' });
});
