const DAY = 86_400_000;
export const MAX_TASKS = 30;
export const MAX_TASK_NAME = 60;
export const MAX_TASK_TARGET = 99;

function customTask(name, period, target) {
  const trimmed = typeof name === 'string' ? name.trim() : '';
  if (!trimmed || trimmed.length > MAX_TASK_NAME ||
      (period !== 'daily' && period !== 'weekly') ||
      !Number.isInteger(target) || target < 1 || target > MAX_TASK_TARGET) return null;
  return { name: trimmed, period, target };
}

const NIGHTWAVE_ID = /^nw:[A-Za-z0-9_-]{1,128}$/;
const SECTIONS = ['section:daily', 'section:weekly', 'section:vendors', 'section:nightwave'];

export function nightwaveTasks(rows, now) {
  const acts = new Map();
  for (const row of rows ?? []) {
    const id = 'nw:' + row.id;
    if (NIGHTWAVE_ID.test(id) && Number.isSafeInteger(row.end) && row.end > now && acts.size < 100) {
      acts.set(id, { ...row, id, target: 1, period: 'live' });
    }
  }
  return [...acts.values()].sort((a, b) => a.end - b.end);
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
  const savedProgress = raw?.progress ?? legacyProgress;
  for (const id of Object.keys(savedProgress ?? {}).filter(id =>
    NIGHTWAVE_ID.test(id) && savedProgress[id]?.end > now).slice(0, 100)) ids.add(id);
  const progress = Object.fromEntries([...ids].flatMap(id => {
    const entry = savedProgress?.[id];
    return Number.isSafeInteger(entry?.end) && entry.end > 0 &&
      Number.isInteger(entry.count) && entry.count >= 0 && entry.count <= MAX_TASK_TARGET
      ? [[id, { end: entry.end, count: entry.count }]] : [];
  }));
  return { tasks, sequence, progress, hidden };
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
  if (entry?.end !== end || !Number.isInteger(entry.count)) return 0;
  return Math.max(0, Math.min(task.target, entry.count));
}

export function evidenceAt(rows, task, now, liveEnd) {
  const evidence = rows?.[task.id];
  if (!evidence || evidence.end <= now || evidence.end !== periodEnd(task.period, now, liveEnd)) return null;
  return { ...evidence, count: Math.min(task.target, evidence.count) };
}

export function updateProgress(state, task, now, liveEnd, delta) {
  const count = progressAt(state, task, now, liveEnd);
  if (count === null) return state;
  return {
    ...state,
    [task.id]: { end: periodEnd(task.period, now, liveEnd), count: Math.max(0, Math.min(task.target, count + delta)) },
  };
}
