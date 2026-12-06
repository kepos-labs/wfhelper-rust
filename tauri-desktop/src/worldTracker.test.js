import assert from 'node:assert/strict';
import test from 'node:test';
import { addTask, evidenceAt, matchesTrackerStatus, nightwaveTasks, periodEnd, progressAt, removeTask,
  restoreTracker, updateProgress } from './worldTracker.js';

const instant = (value) => Date.parse(value);

test('automatic progress expires and cannot complete a different live rotation', () => {
  const task = { id: 'archonHunt', target: 1, period: 'live' };
  const now = instant('2026-12-06T10:00:00Z');
  const end = now + 30_000;
  const rows = { archonHunt: { end, count: 2 } };
  assert.deepEqual(evidenceAt(rows, task, now, end), { end, count: 1 });
  assert.equal(evidenceAt(rows, task, now, end + 1000), null);
  assert.equal(evidenceAt(rows, task, end, end), null);
});

test('Nightwave checkmarks survive closing without world state but expire with their act', () => {
  const now = instant('2026-12-06T10:00:00Z');
  const end = instant('2026-12-07T00:00:00Z');
  const [act] = nightwaveTasks([{ id: 'm1', name: 'Mission', end, points: 4500 }], now);
  const saved = updateProgress({}, act, now, act.end, 1);
  const restored = restoreTracker({ progress: saved }, [], {}, now);
  assert.equal(progressAt(restored.progress, act, now, act.end), 1);
  assert.deepEqual(nightwaveTasks([{ id: 'm1', name: 'Mission', end }], end), []);
  assert.deepEqual(restoreTracker({ progress: saved }, [], {}, end).progress, {});
  const [newAct] = nightwaveTasks([{ id: 'm1', name: 'Mission', end: end + 86_400_000 }], end);
  assert.equal(progressAt(restored.progress, newAct, end, newAct.end), 0);
});

test('a saved custom counter survives reopening and resets only at its UTC boundary', () => {
  const sunday = instant('2026-03-29T23:59:59Z');
  const monday = instant('2026-03-30T00:00:00Z');
  const initial = restoreTracker(null, ['sortie'], { sortie: { end: monday, count: 1 } });
  let state = addTask(initial, '  Mon objectif  ', 'weekly', 3);
  const [task] = state.tasks;
  assert.equal(task.name, 'Mon objectif');
  state = { ...state, progress: updateProgress(state.progress, task, sunday, null, 2) };
  const reopened = restoreTracker(JSON.parse(JSON.stringify(state)), ['sortie']);
  assert.equal(progressAt(reopened.progress, task, sunday, null), 2);
  assert.equal(progressAt(reopened.progress, task, monday, null), 0);
  assert.equal(reopened.progress.sortie.count, 1);
  const removed = removeTask(reopened, task.id);
  assert.equal(removed.progress[task.id], undefined);
  const recreated = addTask(removed, task.name, task.period, task.target);
  assert.notEqual(recreated.tasks[0].id, task.id);
  assert.equal(progressAt(recreated.progress, recreated.tasks[0], sunday, null), 0);
});

test('invalid saved tasks cannot override built-ins or revive orphan progress', () => {
  const end = instant('2026-12-07T00:00:00Z');
  const raw = {
    sequence: 0,
    tasks: [
      { id: 'sortie', name: 'Collision', period: 'weekly', target: 1 },
      { id: 'user-2', name: 'Wrong period', period: 'live', target: 1 },
      { id: 'user-3', name: 'Too many', period: 'daily', target: 100 },
      { id: 'user-4', name: 'Valid', period: 'daily', target: 2 },
      { id: 'user-4', name: 'Duplicate', period: 'daily', target: 2 },
    ],
    progress: {
      sortie: { end, count: 1 },
      'user-2': { end, count: 1 },
      'user-4': { end, count: -1 },
    },
  };
  const state = restoreTracker(raw, ['sortie']);
  assert.deepEqual(state.tasks.map(task => task.name), ['Valid']);
  assert.deepEqual(state.progress, { sortie: { end, count: 1 } });
  assert.equal(addTask(state, '   ', 'weekly', 1), state);
  assert.equal(addTask(state, 'New', 'daily', 1).tasks.at(-1).id, 'user-5');
});

test('UTC daily and weekly boundaries are independent of daylight saving and local dates', () => {
  const sunday = instant('2026-03-29T23:59:59Z');
  const monday = instant('2026-03-30T00:00:00Z');
  assert.equal(periodEnd('daily', sunday), monday);
  assert.equal(periodEnd('weekly', sunday), monday);
  assert.equal(periodEnd('daily', monday), instant('2026-03-31T00:00:00Z'));
  assert.equal(periodEnd('weekly', monday), instant('2026-04-06T00:00:00Z'));
  assert.equal(periodEnd('live', monday, monday), null);
  assert.equal(periodEnd('live', monday, null), null);
});

test('missing or stale live data freezes stored progress and a new confirmed window resets it', () => {
  const before = instant('2026-12-06T10:00:00Z');
  const expiry = instant('2026-12-06T17:00:00Z');
  const sortie = { id: 'sortie', period: 'live', target: 3 };
  const tracked = updateProgress({}, sortie, before, expiry, 2);
  assert.equal(progressAt(tracked, sortie, before, expiry), 2);
  assert.equal(progressAt(tracked, sortie, expiry, expiry), null);
  assert.equal(progressAt(tracked, sortie, before, null), null);
  assert.deepEqual(updateProgress(tracked, sortie, expiry, expiry, 1), tracked);
  assert.equal(progressAt(tracked, sortie, expiry, expiry + 86400000), 0);
  assert.equal(progressAt(updateProgress(tracked, sortie, before, expiry, 5), sortie, before, expiry), 3);
});

test('completed and pending filters follow the actual Monday boundary while hidden rows stay hidden', () => {
  const end = instant('2026-12-07T00:00:00Z');
  const task = { id: 'netracells', period: 'weekly', target: 5 };
  const raw = {
    hidden: ['netracells', 'netracells', 'section:weekly', 'old-task'],
    progress: { netracells: { end, count: 5 } },
  };
  for (const [now, completed] of [[end - 1, true], [end, false]]) {
    const state = restoreTracker(raw, ['netracells'], {}, now);
    const count = progressAt(state.progress, task, now);
    assert.deepEqual(state.hidden, ['netracells', 'section:weekly']);
    assert.equal(matchesTrackerStatus('completed', count, task.target), completed);
    assert.equal(matchesTrackerStatus('pending', count, task.target), !completed);
  }
  assert.equal(matchesTrackerStatus('pending', null, 1), false);
  assert.equal(matchesTrackerStatus('completed', null, 1), false);
});
