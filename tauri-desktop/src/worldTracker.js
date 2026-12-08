const DAY = 86_400_000;
const BIRD3_ANCHOR = Date.UTC(2022, 8, 12);
const WEEK = 7 * DAY;
export const MAX_TASKS = 30;
export const MAX_TASK_NAME = 60;
export const MAX_TASK_TARGET = 99;

function utcDayNumber(timestamp) {
  const date = new Date(timestamp);
  const year = date.getUTCFullYear();
  return (Date.UTC(year, date.getUTCMonth(), date.getUTCDate()) - Date.UTC(year, 0, 1)) / DAY + 1;
}

// WFHelper Electron dailiesLive.ts limits the upcoming days and falls back
// to the season when the source uses its own numbering.
export function upcomingCalendarDays(days, now) {
  const today = utcDayNumber(now);
  const numbered = days.map(day => ({ ...day, number: utcDayNumber(day.date) }));
  const upcoming = numbered.filter(day => day.number >= today);
  return (upcoming.length ? upcoming : numbered).slice(0, 15);
}

function clockPeriod(period) {
  return period === 'daily' || period === 'weekly';
}

function customTask(name, period, target) {
  const trimmed = typeof name === 'string' ? name.trim() : '';
  if (!trimmed || trimmed.length > MAX_TASK_NAME ||
      !clockPeriod(period) ||
      !Number.isInteger(target) || target < 1 || target > MAX_TASK_TARGET) return null;
  return { name: trimmed, period, target };
}

const NIGHTWAVE_ID = /^nw:[A-Za-z0-9_-]{1,128}$/;
const ALERT_ID = /^alert:[A-Za-z0-9_-]{1,128}$/;
const SECTIONS = ['section:daily', 'section:weekly', 'section:vendors', 'section:nightwave', 'section:alerts'];

export function alertTasks(rows, now) {
  const alerts = new Map();
  for (const row of rows ?? []) {
    const id = 'alert:' + row?.id;
    if (typeof row?.id === 'string' && ALERT_ID.test(id) && Number.isSafeInteger(row.end)
        && row.end > now && (row.start == null || row.start <= now) && alerts.size < 100) {
      alerts.set(id, { ...row, id, name: [row.detail, row.name].filter(Boolean).join(' · '), target: 1, period: 'live' });
    }
  }
  return [...alerts.values()].sort((first, second) => first.end - second.end);
}

export function nightwaveTasks(rows, now) {
  const acts = new Map();
  for (const row of rows ?? []) {
    const id = 'nw:' + row.id;
    if (NIGHTWAVE_ID.test(id) && Number.isSafeInteger(row.end) && row.end > now &&
        (row.start == null || row.start <= now) && acts.size < 100) {
      acts.set(id, { ...row, id, target: 1, period: 'live' });
    }
  }
  return [...acts.values()].sort((a, b) => a.end - b.end);
}

export function nightwaveAccountAt(report, season, now) {
  return report && season?.start <= now && now < season.end && report.number === season.number
    && report.start === season.start && report.end === season.end ? report : null;
}

export function restoreTracker(raw, builtInIds, legacyProgress = {}, now = Date.now()) {
  const ids = new Set(builtInIds);
  const tasks = [];
  let sequence = Number.isSafeInteger(raw?.sequence) && raw.sequence >= 0 ? raw.sequence : 0;
  for (const entry of Array.isArray(raw?.tasks) ? raw.tasks : []) {
    const id = entry?.id;
    if (typeof id !== 'string' || !/^user-[1-9][0-9]{0,15}$/.test(id) || ids.has(id)) continue;
    const index = Number(id.slice(5));
    if (!Number.isSafeInteger(index)) continue;
    const task = customTask(entry.name, entry.period, entry.target);
    if (!task) continue;
    ids.add(id);
    tasks.push({ id, ...task });
    sequence = Math.max(sequence, index);
    if (tasks.length === MAX_TASKS) break;
  }
  const visibilityIds = new Set([...ids, ...SECTIONS]);
  const hidden = [...new Set((Array.isArray(raw?.hidden) ? raw.hidden : []).filter(id => visibilityIds.has(id)))];
  const hiddenActs = Object.fromEntries(Object.entries(raw?.hiddenActs ?? {})
    .filter(([id, end]) => NIGHTWAVE_ID.test(id) && Number.isSafeInteger(end) && end > now).slice(0, 100));
  const periods = Object.fromEntries(builtInIds
    .filter(id => clockPeriod(raw?.periods?.[id]))
    .map(id => [id, raw.periods[id]]));
  const savedProgress = raw?.progress ?? legacyProgress;
  for (const pattern of [NIGHTWAVE_ID, ALERT_ID]) {
    for (const id of Object.keys(savedProgress ?? {}).filter(id =>
      pattern.test(id) && savedProgress[id]?.end > now).slice(0, 100)) ids.add(id);
  }
  const progress = Object.fromEntries([...ids].flatMap(id => {
    const entry = savedProgress?.[id];
    return Number.isSafeInteger(entry?.end) && entry.end > 0 &&
      Number.isInteger(entry.count) && entry.count >= 0 && entry.count <= MAX_TASK_TARGET
      ? [[id, { end: entry.end, count: entry.count, ...(clockPeriod(entry.period) ? { period: entry.period } : {}) }]] : [];
  }));
  return { tasks, sequence, progress, hidden, periods, hiddenActs };
}

export function addTask(state, name, period, target) {
  const task = customTask(name, period, target);
  if (!task || state.tasks.length >= MAX_TASKS || state.sequence === Number.MAX_SAFE_INTEGER) return state;
  const sequence = state.sequence + 1;
  return { ...state, sequence, tasks: [...state.tasks, { id: 'user-' + sequence, ...task }] };
}

export function removeTask(state, id) {
  if (!state.tasks.some(task => task.id === id)) return state;
  const progress = { ...state.progress };
  delete progress[id];
  return { ...state, tasks: state.tasks.filter(task => task.id !== id), progress,
    hidden: state.hidden.filter(entry => entry !== id) };
}

export function matchesTrackerStatus(status, count, target) {
  if (status === 'all') return true;
  if (status === 'unavailable') return count === null;
  return count !== null && (status === 'completed' ? count >= target : count < target);
}

export function vendorVisit(visit, now) {
  if (!Number.isSafeInteger(visit?.start) || !Number.isSafeInteger(visit.end)
      || visit.start >= visit.end || visit.end <= now) return null;
  const active = visit.start <= now;
  const offers = visit.inventory ?? visit.offerings;
  return { ...visit, active, countdownEnd: active ? visit.end : visit.start,
    offerCount: active && Array.isArray(offers) ? offers.length : null };
}

export function bird3Shard(now) {
  const weeks = Math.floor((now - BIRD3_ANCHOR) / WEEK);
  return ['azur', 'ambre', 'cramoisi'][((weeks % 3) + 3) % 3];
}

export function trackerTask(state, task) {
  const period = state.periods[task.id];
  return clockPeriod(task.period) && period && period !== task.period ? { ...task, period, basePeriod: task.period } : task;
}

export function setTrackerPeriod(state, task, period) {
  if (!clockPeriod(task.period) || !clockPeriod(period) || trackerTask(state, task).period === period) return state;
  const custom = state.tasks.find(row => row.id === task.id);
  if (custom) {
    const entry = state.progress[task.id];
    const progress = entry && !entry.period
      ? { ...state.progress, [task.id]: { ...entry, period: custom.period } } : state.progress;
    return { ...state, progress, tasks: state.tasks.map(row => row.id === task.id ? { ...row, period } : row) };
  }
  const periods = { ...state.periods };
  if (period === task.period) delete periods[task.id];
  else periods[task.id] = period;
  return { ...state, periods };
}

export function setTrackerTarget(state, id, target) {
  const task = state.tasks.find(row => row.id === id);
  if (!task || !customTask(task.name, task.period, target) || task.target === target) return state;
  return { ...state, tasks: state.tasks.map(row => row.id === id ? { ...row, target } : row) };
}

export function resetTrackerCustomization(state) {
  return { ...state, hidden: [], periods: {}, hiddenActs: {} };
}

export function setNightwaveVisible(state, act, visible, now) {
  if (!NIGHTWAVE_ID.test(act.id) || !Number.isSafeInteger(act.end) || act.end <= now) return state;
  const hiddenActs = { ...state.hiddenActs };
  if (visible) delete hiddenActs[act.id];
  else hiddenActs[act.id] = act.end;
  return { ...state, hiddenActs };
}

export function periodEnd(period, now, liveEnd) {
  if (period === 'live') return Number.isFinite(liveEnd) && liveEnd > now ? liveEnd : null;
  const utcDay = Math.floor(now / DAY) * DAY;
  if (period === 'daily') return utcDay + DAY;
  const weekday = new Date(utcDay).getUTCDay();
  return utcDay + ((8 - weekday) % 7 || 7) * DAY;
}

export function progressAt(state, task, now, liveEnd) {
  const end = periodEnd(task.period, now, liveEnd);
  if (end === null) return null;
  const entry = state[task.id];
  if (entry?.end !== end || (entry.period ?? task.basePeriod ?? task.period) !== task.period || !Number.isInteger(entry.count)) return 0;
  return Math.max(0, Math.min(task.target, entry.count));
}

export function evidenceAt(rows, task, now, liveEnd) {
  const evidence = rows?.[task.id];
  if (!evidence || task.basePeriod || evidence.end <= now || evidence.end !== periodEnd(task.period, now, liveEnd)) return null;
  return { ...evidence, count: Math.min(task.target, evidence.count) };
}

export function updateProgress(state, task, now, liveEnd, delta) {
  const count = progressAt(state, task, now, liveEnd);
  if (count === null) return state;
  return {
    ...state,
    [task.id]: { end: periodEnd(task.period, now, liveEnd), count: Math.max(0, Math.min(task.target, count + delta)),
      ...(clockPeriod(task.period) ? { period: task.period } : {}) },
  };
}
