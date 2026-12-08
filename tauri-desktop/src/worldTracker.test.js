import assert from 'node:assert/strict';
import test from 'node:test';
import { addTask, alertTasks, evidenceAt, matchesTrackerStatus, nightwaveAccountAt, nightwaveTasks, periodEnd, progressAt, removeTask, setNightwaveVisible,
  resetTrackerCustomization, restoreTracker, setTrackerPeriod, setTrackerTarget, trackerTask, updateProgress,
  bird3Shard, upcomingCalendarDays, vendorVisit } from './worldTracker.js';

const instant = (value) => Date.parse(value);

test('1999 calendar shows up to fifteen upcoming UTC days and falls back for other season numbering', () => {
  const now = instant('2026-08-24T00:10:00Z');
  const days = Array.from({ length: 20 }, (_, index) => ({ date: Date.UTC(1999, 0, 235 + index) }));
  const upcoming = upcomingCalendarDays(days, now);
  assert.equal(upcoming.length, 15);
  assert.equal(upcoming[0].number, 236);
  assert.equal(upcoming.at(-1).number, 250);
  assert.equal(upcoming[0].date, days[1].date);
  const season = [{ date: Date.UTC(1999, 0, 1) }, { date: Date.UTC(1999, 0, 2) }];
  assert.deepEqual(upcomingCalendarDays(season, now).map(day => day.number), [1, 2]);
});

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

test('changing frequency isolates daily and weekly progress even when both end at the same Monday', () => {
  const end = instant('2026-12-07T00:00:00Z');
  const now = end - 1;
  const task = { id: 'netracells', period: 'weekly', target: 5 };
  const rows = { netracells: { end, count: 4 } };
  const initial = restoreTracker({ hidden: [task.id], progress: { netracells: { end, count: 3 } } }, [task.id]);
  const daily = setTrackerPeriod(initial, task, 'daily');
  const reopened = restoreTracker(JSON.parse(JSON.stringify(daily)), [task.id]);
  const dailyTask = trackerTask(reopened, task);
  assert.equal(dailyTask.period, 'daily');
  assert.equal(progressAt(reopened.progress, dailyTask, now), 0);
  assert.equal(evidenceAt(rows, dailyTask, now), null);
  assert.deepEqual(reopened.hidden, [task.id]);
  const defaults = resetTrackerCustomization(reopened);
  assert.deepEqual(defaults.hidden, []);
  assert.equal(trackerTask(defaults, task).period, 'weekly');
  assert.equal(progressAt(defaults.progress, task, now), 3);
  assert.equal(progressAt(defaults.progress, task, end), 0);
  assert.equal(evidenceAt(rows, task, now).count, 4);
  assert.equal(setTrackerPeriod(defaults, { ...task, period: 'live' }, 'daily'), defaults);
});

test('only custom targets can be edited, preserving the recorded count and retaining current custom settings on reset', () => {
  const now = instant('2026-12-04T13:00:00Z');
  let state = addTask(restoreTracker(null, []), 'Mon objectif', 'daily', 5);
  const [task] = state.tasks;
  state = { ...state, progress: updateProgress(state.progress, task, now, null, 3) };
  state = setTrackerTarget(state, task.id, 2);
  assert.equal(progressAt(state.progress, state.tasks[0], now), 2);
  state = setTrackerTarget(state, task.id, 8);
  assert.equal(progressAt(state.progress, state.tasks[0], now), 3);
  assert.equal(setTrackerTarget(state, 'netracells', 2), state);
  assert.equal(setTrackerTarget(state, task.id, 0), state);
  state = setTrackerPeriod(state, state.tasks[0], 'weekly');
  state = restoreTracker(JSON.parse(JSON.stringify(resetTrackerCustomization(state))), []);
  assert.deepEqual(state.tasks[0], { ...task, period: 'weekly', target: 8 });
  assert.equal(progressAt(state.progress, state.tasks[0], now), 0);
});

test('Nightwave opt-out is scoped to the current occurrence and cannot hide a rerun', () => {
  const end = instant('2026-12-07T00:00:00Z');
  const task = { id: 'nw:example', period: 'live', target: 1, end };
  const original = restoreTracker(null, [], {}, end - 1);
  const hidden = setNightwaveVisible(original, task, false, end - 1);
  assert.deepEqual(restoreTracker(hidden, [], {}, end - 1).hiddenActs, { [task.id]: end });
  assert.deepEqual(restoreTracker(hidden, [], {}, end).hiddenActs, {});
  assert.equal(setNightwaveVisible(hidden, task, false, end), hidden);
  assert.deepEqual(nightwaveTasks([{ id: 'later', start: end + 1, end: end + 5 }], end), []);
  assert.deepEqual(resetTrackerCustomization(hidden).hiddenActs, {});
  assert.deepEqual(setNightwaveVisible(hidden, task, true, end - 1).hiddenActs, {});
});

test('standing and partial counts require the exact active season and accept zero standing', () => {
  const season = { number: 18, start: 1000, end: 5000 };
  const report = { ...season, standing: 0, acts: { 'nw:example': {end: 4000, current: 2, required: 3} } };
  assert.equal(nightwaveAccountAt(report, season, 3999).standing, 0);
  assert.equal(nightwaveAccountAt(report, {...season, number: 19}, 3999), null);
  assert.equal(nightwaveAccountAt(report, {...season, start: 2000}, 3999), null);
  assert.equal(nightwaveAccountAt(report, season, season.end), null);
  assert.equal(nightwaveAccountAt(null, season, 3999), null);
});

test('alert checkmarks restore by id and expiry, preserving a same-node alert as a separate task', () => {
  const end = instant('2026-12-07T00:00:00Z');
  const feed = [
    { id: 'a', name: 'Venus', detail: 'Defense', rewards: ['Ferrite'], end },
    { id: 'b', name: 'Venus', detail: 'Defense', end },
    { name: 'Unknown identity', end },
  ];
  const [first, second] = alertTasks(feed, end - 1);
  assert.equal(first.name, 'Defense · Venus');
  assert.deepEqual(first.rewards, ['Ferrite']);
  const saved = updateProgress({}, first, end - 1, first.end, 1);
  const reopened = restoreTracker({ progress: saved, hidden: ['section:alerts'] }, [], {}, end - 1);
  assert.equal(progressAt(reopened.progress, first, end - 1, first.end), 1);
  assert.equal(progressAt(reopened.progress, second, end - 1, second.end), 0);
  assert.deepEqual(reopened.hidden, ['section:alerts']);
  assert.deepEqual(alertTasks(feed, end), []);
  const [renewed] = alertTasks([{ ...feed[0], end: end + 1_000 }], end);
  assert.equal(progressAt(reopened.progress, renewed, end, renewed.end), 0);
  assert.deepEqual(restoreTracker(reopened, [], {}, end).progress, {});
});

test('a vendor visit rolls its countdown from arrival to departure while preserving the visit check', () => {
  const task = { id: 'baro', period: 'live', target: 1 };
  const start = instant('2026-12-11T14:00:00Z');
  const end = instant('2026-12-13T14:00:00Z');
  const entry = { start, end, inventory: [{ name: 'Example' }] };
  const before = vendorVisit(entry, start - 1);
  assert.equal(before.countdownEnd, start);
  assert.equal(before.offerCount, null);
  const progress = updateProgress({}, task, start - 1, before.end, 1);
  const during = vendorVisit(entry, start);
  assert.equal(during.countdownEnd, end);
  assert.equal(during.offerCount, 1);
  assert.equal(progressAt(progress, task, start, during.end), 1);
  assert.equal(vendorVisit(entry, end), null);
  const next = vendorVisit({ start: end + 100, end: end + 200, inventory: [] }, end);
  assert.equal(progressAt(progress, task, end, next.end), 0);
});

test('Bird 3 shard colors advance on Monday UTC from the upstream anchor', () => {
  const start = instant('2022-09-12T00:00:00Z');
  const week = 7 * 86_400_000;
  assert.equal(bird3Shard(start - 1), 'cramoisi');
  assert.equal(bird3Shard(start), 'azur');
  assert.equal(bird3Shard(start + week), 'ambre');
  assert.equal(bird3Shard(start + 2 * week), 'cramoisi');
  assert.equal(bird3Shard(start + 3 * week), 'azur');
});
