import test from 'node:test';
import assert from 'node:assert/strict';
import { baroBudget, baroOffersForVisit } from './baroVisits.js';

test('historical offers use selected-period prices and include items absent from latest summary', () => {
  const recent = [{ id: 'a', name: 'Relique A', credits: 500, ducats: 100, current: true, lastSeen: 300, owned: true }];
  const visit = { activation: 100, offers: [
    { id: 'a', name: 'Relique A', credits: 300, ducats: null, owned: null },
    { id: '/Lotus/b', name: 'Relique B', credits: 10, ducats: 20, owned: null },
  ] };
  assert.deepEqual(baroOffersForVisit(recent, visit, {available:true, ids:[]}), [
    { id:'a', name:'Relique A', credits:300, ducats:null, current:false, lastSeen:100, owned:true },
    { id:'/Lotus/b', name:'Relique B', credits:10, ducats:20, current:false, lastSeen:100, owned:false },
  ]);
  assert.equal(baroOffersForVisit(recent, null, null), recent);
  assert.equal(baroOffersForVisit(recent, visit, null)[1].owned,null);
});

test('a partial Baro price keeps the other currency shortfall and excludes future wishes', () => {
  const offers = [
    { id: 'a', current: true, ducats: 250, credits: null },
    { id: 'b', current: true, ducats: 0, credits: 500 },
    { id: 'c', current: false, ducats: 10_000, credits: 10_000 },
    { id: 'd', current: true, ducats: null, credits: null },
  ];
  const wishes = { a: { quantity: 2 }, b: { quantity: 1 }, c: { quantity: 1 } };
  assert.deepEqual(baroBudget(offers, wishes, { ducats: 350, credits: 0 }), {
    ducats: { total: 500, balance: 350, shortfall: 150 },
    credits: { total: null, balance: 0, shortfall: null },
    absent: 1,
    unknownOffers: 1,
  });
  assert.deepEqual(baroBudget(offers, { b: { quantity: 2 } }, { credits: 1_000 }), {
    ducats: { total: 0, balance: null, shortfall: null },
    credits: { total: 1_000, balance: 1_000, shortfall: 0 },
    absent: 0,
    unknownOffers: 0,
  });
});

test('historic aliases without a canonical item id keep unknown ownership', () => {
  const visit = { activation: 100, offers: [{ id: 'not-in-catalog', name: 'Unknown' }] };
  assert.equal(baroOffersForVisit([], visit, {available:true, ids:[]})[0].owned, null);
});
