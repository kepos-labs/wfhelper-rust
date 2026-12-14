import assert from 'node:assert/strict';
import test from 'node:test';
import { foundryReservations, manualReservation, protectionKey, readDefaultReserve, readProtections, setReservation, stockProtection, writeProtections } from './inventoryReservations.js';

test('joins by exact ID and counts only the stock that covers the demand', () => {
  const result = foundryReservations([
    { id: '/A', name: 'Same name', needed: '3', owned: '20', missing: '0' },
    { id: '/A', name: 'Same name', needed: '4', owned: '2', missing: '2' },
    { id: '/B', name: 'Same name', needed: '5', owned: '1', missing: '4' },
  ]);
  assert.deepEqual(result.get('/A'), { needed: 7n, reserved: 5n, missing: 2n });
  assert.deepEqual(result.get('/B'), { needed: 5n, reserved: 1n, missing: 4n });
});

test('complete sets after reservation account for required copies per set', () => {
  const parts = [{ id: '/A', owned: '10', required: '2' }, { id: '/B', owned: '4', required: '1' }];
  const reservations = new Map([['/A', { reserved: 5n }]]);
  assert.equal(setReservation(parts, reservations).possible, 2n);
  reservations.set('/A', { reserved: 20n });
  assert.equal(setReservation(parts, reservations).possible, 0n);
});

test('manual locks and spare floors follow exact IDs and survive storage without affecting namesakes', () => {
  const item = { id: '/Lotus/A', name: 'Same', quantity: 3n };
  const other = { ...item, id: '/Lotus/B' };
  const protections = readProtections([['item', item.id, true, 1], ['item', other.id, false, 4], ['item', '/Lotus/C', true, -1]]);
  assert.deepEqual(readProtections(writeProtections(protections)), protections);
  assert.equal(protections.size, 2);
  assert.deepEqual(manualReservation(item, protections), { reserved: 3n, free: 0n });
  protections.set(protectionKey(item), { locked: false, spare: 1 });
  assert.deepEqual(manualReservation(item, protections), { reserved: 1n, free: 2n });
  assert.deepEqual(manualReservation(other, protections), { reserved: 3n, free: 0n });
});

test('Prime set floors and constituent protections overlap without double deduction', () => {
  const set = { id: '/Lotus/Weapon', quantity: 5n, parts: [{ id: '/Lotus/Part', owned: '10', required: '2' }] };
  const protections = readProtections([['set', set.id, false, 1], ['item', '/Lotus/Part', false, 3], ['item', set.id, true, 0]]);
  assert.deepEqual(manualReservation(set, protections), { reserved: 2n, free: 3n });
});

test('default reserve yields to a zero override and resumes after the override is cleared', () => {
  const item = { id: '/Lotus/A', quantity: 5n };
  const key = protectionKey(item);
  const protections = readProtections([['item', item.id, false, 0]]);
  assert.equal(manualReservation(item, protections, 2).free, 5n);
  assert.equal(readProtections(writeProtections(protections)).get(key).spare, 0);
  protections.set(key, { locked: true, spare: null });
  assert.equal(manualReservation(item, protections, 2).free, 0n);
  protections.delete(key);
  assert.equal(manualReservation(item, protections, 2).free, 3n);
  assert.equal(readDefaultReserve(-1), 0);
  assert.equal(readDefaultReserve(1000), 0);
});

test('the default protects components unless the component explicitly overrides it', () => {
  const set = { id: '/Lotus/Weapon', quantity: 3n, parts: [{ id: '/Lotus/Part', owned: '3', required: '1' }] };
  const protections = readProtections([['set', set.id, false, 0]]);
  assert.equal(manualReservation(set, protections, 1).free, 2n);
  protections.set(protectionKey(set.parts[0]), { locked: false, spare: 0 });
  assert.equal(manualReservation(set, protections, 1).free, 3n);
});

test('equipped stock, the last mastery copy and both objective reports share a maximum floor', () => {
  const id = '/Lotus/A';
  const item = { id, quantity: 5n, protection: {
    equipment_reserved: '1', equipment_complete: true, mastery_pending: true, tradable: true,
  } };
  const foundry = new Map([[id, { reserved: 3n }]]);
  const mastery = new Map([[id, { reserved: 2n }]]);
  const common = { protections: new Map(), foundry, mastery, defaultReserve: 2 };
  assert.deepEqual(stockProtection(item, common), {
    reserved: 3n, free: 2n, reasons: ['foundry'], unknown: [],
  });
  assert.equal(stockProtection({ ...item, quantity: 1n }, { ...common, foundry: new Map(), mastery: new Map(), defaultReserve: 0 }).free, 0n);
});

test('missing equipment, tradability or recipe evidence never marks stock free', () => {
  const id = '/Lotus/A';
  const item = { id, quantity: 5n, protection: {
    equipment_reserved: '1', equipment_complete: false, mastery_pending: false, tradable: null,
  } };
  const common = { protections: new Map(), foundry: new Map(), mastery: null };
  assert.deepEqual(stockProtection(item, common), {
    reserved: 1n, free: null, reasons: ['equipment'], unknown: ['equipment', 'tradability', 'mastery'],
  });
  const protections = readProtections([['item', id, true, null]]);
  assert.equal(stockProtection(item, { ...common, protections }).free, 0n);
});

test('an exact set respects shared component floors and calculates whole packages', () => {
  const part = { id: '/Lotus/Part', owned: '9', required: '2' };
  const surplusPart = { id: '/Lotus/Surplus', owned: '12', required: '1' };
  const set = { id: '/Lotus/Set', quantity: 4n, parts: [part, surplusPart] };
  const facts = { equipment_reserved: '0', equipment_complete: true, mastery_pending: false, tradable: true };
  const protections = readProtections([['set', set.id, false, 1], ['item', part.id, false, 3]]);
  const foundry = new Map([[part.id, { reserved: 4n }], [surplusPart.id, { reserved: 9n }]]);
  const mastery = new Map([[part.id, { reserved: 2n }]]);
  const partFacts = new Map([[part.id, facts], [surplusPart.id, facts]]);
  assert.deepEqual(stockProtection(set, { protections, foundry, mastery, partFacts }), {
    reserved: 2n, free: 2n, reasons: ['component'], unknown: [],
  });
  assert.equal(stockProtection(set, { protections, foundry, mastery, partFacts: new Map() }).free, null);
});
