import assert from 'node:assert/strict';
import test from 'node:test';
import { readRelicEra, writeRelicEra } from './relicEra.js';

const eras = ['Toutes', 'Lith', 'Requiem', 'Omnia'];

test('restores the era across planner openings and ignores removed era choices', () => {
  const saved = new Map();
  const browser = { localStorage: { getItem: key => saved.get(key), setItem: (key, value) => saved.set(key, value) } };
  assert.equal(readRelicEra(eras, browser), 'Toutes');
  writeRelicEra('Omnia', eras, browser);
  assert.equal(readRelicEra(eras, browser), 'Omnia');
  assert.equal(readRelicEra(['Toutes', 'Lith'], browser), 'Toutes');
  writeRelicEra('Indisponible', eras, browser);
  assert.equal(readRelicEra(eras, browser), 'Omnia');
});

test('falls back to the default if local storage is unavailable', () => {
  const browser = { get localStorage() { throw new Error('Storage disabled'); } };
  assert.equal(readRelicEra(eras, browser), 'Toutes');
  assert.doesNotThrow(() => writeRelicEra('Lith', eras, browser));
});
