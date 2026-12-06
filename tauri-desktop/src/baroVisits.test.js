import test from 'node:test';
import assert from 'node:assert/strict';
import { baroOffersForVisit } from './baroVisits.js';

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
