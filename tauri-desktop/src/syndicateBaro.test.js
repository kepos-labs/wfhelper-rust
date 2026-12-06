import test from 'node:test';
import assert from 'node:assert/strict';
import { baroCurrentOffer, baroLastSeen } from './syndicateBaro.js';

test('Baro reports the exact item and never uses names shared by a different item', () => {
  const id = '/Lotus/Items/Target';
  const data = { history: { rows: [
    { id: '/Lotus/Items/Homonym', name: 'Same name', lastSeen: 500 },
    { id: '/Lotus/Items/Target', name: 'Different localized label', lastSeen: 100 },
    { id: '/Lotus/Items/UnknownDate', lastSeen: null },
    { id: '/Lotus/Items/Future', lastSeen: 1000 },
  ] } };
  assert.equal(baroLastSeen(data, id, 800), 100);
  assert.equal(baroLastSeen(data, '/Lotus/StoreItems/Items/Target', 800), 100);
  assert.equal(baroLastSeen(data, '/Lotus/Items/Missing', 800), null);
  assert.equal(baroLastSeen(data, '/Lotus/Items/UnknownDate', 800), null);
  assert.equal(baroLastSeen(data, '/Lotus/Items/Future', 800), null);
  assert.equal(baroLastSeen(null, id, 800), null);
});

test('only an exact offer observed during the active Baro visit qualifies', () => {
  const id = '/Lotus/Items/Target';
  const visit = { activation: 100, expiry: 300, offers: [{ id, name: 'Same label' }] };
  const payload = (updated, visits = [visit]) => ({ history: { updated, visits } });
  assert.equal(baroCurrentOffer(payload(150), id, 250), visit);
  assert.equal(baroCurrentOffer(payload(150), '/Lotus/StoreItems/Items/Target', 250), visit);
  assert.equal(baroCurrentOffer(payload(150), '/Lotus/Items/Homonym', 250), null);
  assert.equal(baroCurrentOffer(payload(150), id, 300), null);
  assert.equal(baroCurrentOffer(payload(99), id, 250), null);
  assert.equal(baroCurrentOffer(payload(251), id, 250), null);
  assert.equal(baroCurrentOffer(payload(150, [{ ...visit, offers: [] }]), id, 250), null);
  assert.equal(baroCurrentOffer(null, id, 250), null);
});
