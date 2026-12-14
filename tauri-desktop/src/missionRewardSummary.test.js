import assert from 'node:assert/strict';
import test from 'node:test';
import { missionHistoryOverview, missionRewardSource, missionPeriodStart, rewardSummary, withReward } from './missionRewardSummary.js';

test('les fenêtres de mission restent glissantes sauf pour aujourd’hui', () => {
  const now = new Date(2026, 9, 27, 12);
  for (const days of [7, 30]) {
    assert.equal(now.getTime() - missionPeriodStart(days, now), days * 86_400_000);
  }
  assert.equal(missionPeriodStart(1, now), new Date(2026, 9, 27).getTime());
  assert.equal(missionPeriodStart('all', now), null);
});

const ferrite = '/Lotus/Items/Ferrite';
const item = (key, name, quantity) => ({ key, name, quantity });

test('aggregates an exact reward identity across observations with full integer precision', () => {
  const rows = [
    { count: '3', items: [item(ferrite, 'Ferrite', '9007199254740993'),
      item('/Other/Ferrite', 'Ferrite', '5')] },
    { count: '1', items: [item(ferrite, 'Ferrite', '2')] },
  ];
  assert.deepEqual(rewardSummary(rows), [
    { key: ferrite, name: 'Ferrite', quantity: 9007199254740995n, reports: 2 },
    { key: '/Other/Ferrite', name: 'Ferrite', quantity: 5n, reports: 1 },
  ]);
  assert.deepEqual(withReward(rows, ferrite), rows);
  assert.deepEqual(withReward(rows, '/Other/Ferrite'), [rows[0]]);
  assert.deepEqual(withReward(rows, '/None'), []);
});

test('mission overview uses the local day of each grouped report and keeps latest across the whole history', () => {
  const rows = [
    { id: 'grouped', date: new Date(2026, 11, 6, 0, 0).getTime(), count: '9007199254740993' },
    { id: 'previous-day', date: new Date(2026, 11, 5, 23, 59).getTime(), count: '6' },
    { id: 'latest', date: new Date(2026, 11, 6, 22, 0).getTime(), count: '2' },
  ];
  assert.deepEqual(missionHistoryOverview(rows, '2026-12-06'), {
    latest: rows[2], records: 3, today: 9007199254740995n,
  });
  assert.deepEqual(missionHistoryOverview(rows, '2026-12-07'), {
    latest: rows[2], records: 3, today: 0n,
  });
  assert.deepEqual(missionHistoryOverview([], '2026-12-06'), { latest: null, records: 0, today: 0n });
});

test('reward links use exact Lotus identifiers, never a lookalike or name fallback', () => {
  const first = { key: '/Lotus/Items/FirstReward', name: 'Même nom' };
  const second = { key: '/Lotus/Items/SecondReward', name: 'Même nom' };
  assert.deepEqual(missionRewardSource(first), { id: first.key, name: first.name });
  assert.deepEqual(missionRewardSource(second), { id: second.key, name: second.name });
  for (const key of ['/Other/Items/FirstReward', '/Lotus', '/Lotus/Foo\nBar', '/Lotus/Foo?text']) {
    assert.equal(missionRewardSource({ ...first, key }), null);
  }
  assert.equal(missionRewardSource({ ...first, name: '' }), null);
});
