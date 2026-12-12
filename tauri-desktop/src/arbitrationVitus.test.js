import test from 'node:test';
import assert from 'node:assert/strict';
import { readVitus, saveVitus } from './arbitrationVitus.js';
import { vitusRate } from './arbitrationComparison.js';

test('zéro remplace le modèle, effacer rétablit l’estimation et restaurer reprend le fichier', () => {
  const data = new Map();
  const browser = { localStorage: {
    getItem: key => data.get(key) ?? null, setItem: (key, value) => data.set(key, value), removeItem: key => data.delete(key),
  } };
  const run = { id: '2026-12-10_10-00-00', date: 1796896800000, vitus: 8, duration: 120, stats: { vitusPerMin: 1 } };
  saveVitus(run, '0', browser);
  for (const text of ['-2', '1.2', '3x']) assert.throws(() => saveVitus(run, text, browser));
  assert.equal(vitusRate(readVitus(run, browser)), 0);
  assert.equal(readVitus({ ...run, date: run.date + 1 }, browser).vitus, 8);
  saveVitus(run, '', browser);
  assert.equal(vitusRate(readVitus(run, browser)), 1);
  saveVitus(run, undefined, browser);
  assert.equal(readVitus(run, browser).vitus, 8);
});
