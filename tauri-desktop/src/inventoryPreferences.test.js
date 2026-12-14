import test from 'node:test';
import assert from 'node:assert/strict';
import { groupPreferences, readGroup, saveGroup, inventoryFavorite, toggleInventoryFavorite } from './inventoryPreferences.js';
import { MARKET_FAVORITES_KEY } from './marketFavorites.js';

function localStore(t) {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'localStorage');
  const storage = new Map();
  Object.defineProperty(globalThis, 'localStorage', {
    configurable: true, value: { getItem: key => storage.get(key), setItem: (key, value) => storage.set(key, value) },
  });
  t.after(() => {
    if (descriptor) Object.defineProperty(globalThis, 'localStorage', descriptor);
    else delete globalThis.localStorage;
  });
  return storage;
}

test('group filters survive switching and reset without contaminating other groups', t => {
  localStore(t);
  saveGroup('mods', { rankFilter: 'no', valueScope: 'prime', valueFloor: 10, sort: 'platinum-asc', minimum: 7 });
  saveGroup('parts', { copies: true, sort: 'ducats', valueFloor: 5, rankFilter: 'yes' });
  assert.equal(readGroup('parts').rankFilter, '');
  saveGroup('parts', groupPreferences('parts'));
  assert.deepEqual(readGroup('parts'), groupPreferences('parts'));
  assert.deepEqual(readGroup('mods'), groupPreferences('mods',
    { rankFilter: 'no', valueScope: 'prime', valueFloor: 10, sort: 'platinum-asc', minimum: 7 }));
  assert.deepEqual(groupPreferences('resources', { minimum: 3, rankFilter: 'yes', resourceMinimum: '-5',
    sort: 'platinum', favorite: 'yes', category: 7, copies: 'no' }), groupPreferences('resources'));
  assert.equal(groupPreferences('sets', { sort: 'missing-parts' }).sort, 'name');
  assert.equal(groupPreferences('arcanes', { rankFilter: 'yes' }).valueScope, 'tradable');
});

test('market favorites keep ranks and subtypes distinct and cannot silently delete alerts', t => {
  const storage = localStore(t);
  const item = { group: 'mods', name: 'Mod' };
  const estimate = { slug: 'fixture', max_rank: 10 };
  const zero = inventoryFavorite({ ...item, rank: 0 }, estimate);
  const max = inventoryFavorite({ ...item, rank: 10 }, estimate);
  assert.equal(inventoryFavorite({ ...item, rank: null }, estimate), null);
  const alert = { ...max, alert: { side: 'sell', price: '9' } };
  storage.set(MARKET_FAVORITES_KEY, JSON.stringify([alert]));
  assert.deepEqual(toggleInventoryFavorite(zero), [alert, zero]);
  assert.throws(() => toggleInventoryFavorite(max), /alerte/);
  assert.deepEqual(toggleInventoryFavorite(zero), [alert]);
  const relic = { slug: 'relic', subtypes: ['intact', 'radiant'] };
  const row = { group: 'relics', id: '/Lotus/LithA1Platinum', name: 'Lith A1' };
  assert.equal(inventoryFavorite(row, relic).subtype, 'radiant');
  assert.equal(inventoryFavorite({ ...row, id: '/Lotus/LithA1Bronze' }, relic).subtype, 'intact');
  assert.equal(inventoryFavorite({ ...row, id: '/Lotus/LithA1' }, relic), null);
});
