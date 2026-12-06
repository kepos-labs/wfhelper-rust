import test from 'node:test';
import assert from 'node:assert/strict';
import { baroLastSeen } from './syndicateBaro.js';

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
