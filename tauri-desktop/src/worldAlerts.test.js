import assert from 'node:assert/strict';
import test from 'node:test';
import { alertsEnabled, dueWorldAlerts, newFissureAlerts, readWorldAlerts } from './worldAlerts.js';

const now = Date.parse('2026-12-06T14:00:00Z');
const minute = 60_000;
const settings = { baro: true, minutes: 15, cycles: ['Terre'], tiers: ['Axi'] };

test('only active, selected rotations inside the lead window alert once across restarts', () => {
  const end = now + 15 * minute;
  const data = {
    baro: { start: now - minute, end, location: 'Relais' },
    cycles: [{ name: 'Terre', phase: 'Jour', end }, { name: 'Cetus', end }],
    fissures: [
      { id: 'public-fissure-a', tier: 'Axi', mode: 'Normale', node: 'Nœud A', end },
      { id: 'public-fissure-a', tier: 'Axi', mode: 'Normale', node: 'Nœud A', end },
      { tier: 'Lith', mode: 'Normale', node: 'Nœud B', end },
    ],
  };
  assert.deepEqual(dueWorldAlerts(data, settings, {}, now - 1), []);
  const due = dueWorldAlerts(data, settings, {}, now);
  assert.deepEqual(due.map(entry => entry.kind), ['baro', 'cycle', 'fissure']);
  assert.deepEqual(due.map(entry => entry.nativeId), ['departure', 'Terre', 'public-fissure-a']);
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
  assert.deepEqual(clean.settings, { minutes: 15, cycleMinutes: 15, baro: false, baroArrival: false, varziaRotation: false, cycles: ['Terre'], tiers: ['Axi'], rules: [] });
  assert.deepEqual(clean.seen, { 'cycle:test': now + 1 });
});

test('cycle lead time inherits legacy preferences and can change without altering Baro or fissure reminders', () => {
  const end = now + 30 * minute;
  const data = {
    baro: { start: now - minute, end },
    cycles: [{ name: 'Terre', end }],
    fissures: [{ tier: 'Axi', mode: 'Normale', node: 'Nœud A', end }],
  };
  const legacy = { ...settings, minutes: 30 };
  const restored = values => readWorldAlerts({ settings: { ...legacy, ...values } }, now).settings;
  const kinds = prefs => dueWorldAlerts(data, prefs, {}, now + 1).map(entry => entry.kind);
  assert.equal(readWorldAlerts(null, now).settings.cycleMinutes, 3);
  assert.deepEqual(kinds(restored({})), ['baro', 'cycle', 'fissure']);
  assert.deepEqual(kinds(restored({ cycleMinutes: 0 })), ['baro', 'fissure']);
  assert.deepEqual(kinds(restored({ minutes: 15, cycleMinutes: 120 })), ['cycle']);
  assert.equal(restored({ cycleMinutes: 121 }).cycleMinutes, 30);
});

test('arrival and vendor rotation each enable monitoring independently of departure', () => {
  for (const key of ['baroArrival', 'varziaRotation']) {
    const { settings } = readWorldAlerts({ settings: { [key]: true } }, now);
    assert.equal(settings.baro, false);
    assert.equal(alertsEnabled(settings), true);
  }
  assert.equal(alertsEnabled(readWorldAlerts(null, now).settings), false);
});

test('new-fissure rules require all configured attributes and suppress baseline, duplicates and stale snapshots', () => {
  const end = now + 60 * minute;
  const make = (node, mission = 'Extermination', mode = 'Tempête · Route de l’Acier', tier = 'Axi') =>
    ({ node, mission, mode, tier, end });
  const baseline = { source: now, fissures: [make('First (Void)')] };
  const next = { source: now + 1, fissures: [
    ...baseline.fissures, make('Second (Void)'), make('Second (Void)'), make('Wrong (Mars)'),
    make('Wrong (Void)', 'Defense'), make('Normal (Void)', 'Exterminate', 'Normale'), make('Lith (Void)', 'Exterminate', 'Route de l’Acier', 'Lith'),
  ] };
  const settings = { rules: [{ tier: 'Axi', mode: 'steel', mission: 'Exterminate', planet: 'Void' }] };
  assert.deepEqual(newFissureAlerts(null, baseline, settings, {}, now), []);
  const notices = newFissureAlerts(baseline, next, settings, {}, now + 1);
  assert.deepEqual(notices.map(row => row.label), ['Nouvelle fissure Axi · Second (Void) · Tempête · Route de l’Acier']);
  const seen = Object.fromEntries(notices.map(row => [row.id, row.end]));
  assert.deepEqual(newFissureAlerts(baseline, next, settings, seen, now + 1), []);
  assert.deepEqual(newFissureAlerts(next, baseline, settings, {}, now + 2), []);
  assert.deepEqual(newFissureAlerts(baseline, next, settings, {}, end), []);
});
