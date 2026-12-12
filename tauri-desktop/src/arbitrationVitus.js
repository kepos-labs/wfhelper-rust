import { activityNoteKey } from './activityNotes.js';

export function vitusKey(run) {
  return activityNoteKey('arbitrations', run)?.replace('activity-note', 'activity-vitus') ?? null;
}

export function readVitus(run, browser = window) {
  const key = vitusKey(run);
  if (!key) return run;
  const stored = browser.localStorage.getItem(key);
  if (stored === null) return run;
  const value = JSON.parse(stored);
  if (value !== null && (!Number.isSafeInteger(value) || value < 0)) throw new Error('Quantité locale invalide.');
  return { ...run, vitus: value, localVitus: true };
}

export function saveVitus(run, text, browser = window) {
  const key = vitusKey(run);
  if (!key) throw new Error('Identifiant de partie incompatible.');
  if (text === undefined) {
    browser.localStorage.removeItem(key);
    return;
  }
  const value = text === '' ? null : Number(text);
  if (value !== null && (!/^\d+$/.test(text) || !Number.isSafeInteger(value))) {
    throw new Error('Saisis un nombre entier positif ou nul.');
  }
  browser.localStorage.setItem(key, JSON.stringify(value));
}
