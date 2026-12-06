import assert from 'node:assert/strict';
import test from 'node:test';
import { dueWorldAlerts, readWorldAlerts } from './worldAlerts.js';

const now = Date.parse('2026-12-06T14:00:00Z');
const minute = 60_000;
const settings = { baro: true, minutes: 15, cycles: ['Terre'], tiers: ['Axi'] };

test('only active, selected rotations inside the lead window alert once across restarts', () => {
  const end = now + 15 * minute;
  const data = {
    baro: { start: now - minute, end, location: 'Relais' },
    cycles: [{ name: 'Terre', phase: 'Jour', end }, { name: 'Cetus', end }],
    fissures: [
      { tier: 'Axi', mode: 'Normale', node: 'Nœud A', end },
      { tier: 'Axi', mode: 'Normale', node: 'Nœud A', end },
      { tier: 'Lith', mode: 'Normale', node: 'Nœud B', end },
    ],
  };
  assert.deepEqual(dueWorldAlerts(data, settings, {}, now - 1), []);
  const due = dueWorldAlerts(data, settings, {}, now);
  assert.deepEqual(due.map(entry => entry.kind), ['baro', 'cycle', 'fissure']);
  const remembered = JSON.parse(JSON.stringify(Object.fromEntries(due.map(entry => [entry.id, entry.end]))));
  assert.deepEqual(dueWorldAlerts(data, settings, remembered, now + 1), []);
  assert.deepEqual(dueWorldAlerts(data, settings, {}, end), []);
  data.baro.start = now + minute;
  assert.ok(dueWorldAlerts(data, settings, {}, now).every(entry => entry.kind !== 'baro'));
  data.baro.start = now - minute;
  data.cycles[0].end += minute;
  assert.deepEqual(dueWorldAlerts(data, settings, remembered, now + minute).map(x => x.kind), ['cycle']);
});

test('malformed local preferences start safely and expired deduplication entries are dropped', () => {
  const raw = { settings: { minutes: 2, baro: 'yes', cycles: ['Terre', 'Terre', 'other'], tiers: ['Axi', 'bad'] },
    seen: { 'cycle:test': now + 1, 'cycle:old': now, 'bad:1': now + 1 } };
  const clean = readWorldAlerts(raw, now);
  assert.deepEqual(clean.settings, { minutes: 15, baro: false, cycles: ['Terre'], tiers: ['Axi'] });
  assert.deepEqual(clean.seen, { 'cycle:test': now + 1 });
});
