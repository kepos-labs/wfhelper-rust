import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { filterRivenOffers, matchesRivenGrades, scoreRivenOffers, validBounds } from './rivenFilters.js';

test('la recherche distingue le signe, les attributs obligatoires et la similarité avant le prix', () => {
  const crit = { key: 'critical_chance', positive: true };
  const zoom = { key: 'zoom', positive: false };
  const slots = [{ ...crit, required: true }, zoom];
  const rows = [
    { price: 5, attributes: [zoom] },
    { price: 6, attributes: [crit, { ...zoom, positive: true }] },
    { price: 12, attributes: [crit, zoom] },
    { price: 9, attributes: [crit, zoom] },
  ];
  assert.deepEqual(scoreRivenOffers(rows, slots, false, 50).map(r => [r.price, r.similarity]),
    [[9, 100], [12, 100], [6, 50]]);
  assert.deepEqual(scoreRivenOffers(rows, slots, true, 0).map(r => r.price), [9, 12]);
  assert.deepEqual(scoreRivenOffers(rows, slots, false, 51).map(r => r.price), [9, 12]);
});

test('active and reroll filters retain observed zero but exclude missing values', () => {
  const rows = [
    { id: 'zero', direct: false, price: 37, rerolls: 0, seller_status: 'ingame' },
    { id: 'missing', direct: false, price: 35, rerolls: null, seller_status: 'online' },
    { id: 'offline', direct: false, price: 38, rerolls: 0, seller_status: 'offline' },
    { id: 'one', direct: false, price: 1, rerolls: 0, seller_status: 'online' },
    { id: 'direct', direct: true, price: 40, rerolls: 0, seller_status: 'online' },
    { id: 'expensive', direct: false, price: 41, rerolls: 0, seller_status: 'online' },
  ];
  assert.deepEqual(filterRivenOffers(rows, { kind: 'auction', activeOnly: true, rerollsMax: 0, priceMax: 40, hideOne: true })
    .map(row => row.id), ['zero']);
  assert.deepEqual(filterRivenOffers(rows, { kind: 'direct', priceMin: 40, priceMax: 40 }).map(row => row.id), ['direct']);
  assert.equal(validBounds(42, 40), false);
  assert.equal(validBounds(undefined, 0), true);
  assert.deepEqual(filterRivenOffers(rows, { priceMin: 42, priceMax: 40 }), []);
});

test('grade families match the overall grade while attribute grades are exact', () => {
  const row = { grade: 'A-', attributes: [{ grade: 'S' }, { grade: 'A+' }] };
  assert.equal(matchesRivenGrades(row, 'A', 'S'), true);
  assert.equal(matchesRivenGrades(row, 'A', 'A'), false);
  assert.equal(matchesRivenGrades(row, 'B', 'S'), false);
  assert.equal(matchesRivenGrades({ grade: null, attributes: [] }, 'A', ''), false);
});
