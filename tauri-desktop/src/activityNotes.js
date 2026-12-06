const prefix = 'wfhelper.activity-note.v1';
const runId = /^\d{4}-\d{2}-\d{2}_\d{2}-\d{2}-\d{2}(?:-\d+)?$/;
export const activityNoteLimit = 2000;

export function activityNoteKey(kind, row) {
  if (!['arbitrations', 'profit-taker'].includes(kind)
    || typeof row.id !== 'string' || row.id.length > 64 || !runId.test(row.id)
    || !Number.isSafeInteger(row.date) || row.date <= 0) return null;
  return `${prefix}:${kind}:${row.id}:${row.date}`;
}

export function readActivityNote(key, browser = window) {
  return browser.localStorage.getItem(key) ?? '';
}

export function saveActivityNote(key, note, browser = window) {
  const text = note.trim();
  if (text.length > activityNoteLimit) throw new RangeError('Note trop longue.');
  if (text) browser.localStorage.setItem(key, text);
  else browser.localStorage.removeItem(key);
  return text;
}
