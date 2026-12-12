import { activityNoteKey } from './activityNotes.js';

export const maxProfitTakerTags = 12;
export const maxProfitTakerTagLength = 32;
export const tagKey = value => value.trim().replace(/\s+/gu, ' ').toLowerCase();

export function cleanProfitTakerTags(raw) {
  if (!Array.isArray(raw)) return [];
  const tags = new Map();
  for (const value of raw) {
    if (typeof value !== 'string') continue;
    const tag = Array.from(value.trim().replace(/\s+/gu, ' ')).slice(0, maxProfitTakerTagLength).join('').trimEnd();
    if (!tag || /\p{Cc}/u.test(tag) || tags.has(tagKey(tag))) continue;
    tags.set(tagKey(tag), tag);
    if (tags.size >= maxProfitTakerTags) break;
  }
  return [...tags.values()];
}

export function profitTakerTagStorageKey(row, kind = 'profit-taker') {
  return activityNoteKey(kind, row)?.replace('activity-note', 'activity-tags') ?? null;
}

export function readProfitTakerTags(key, browser = window) {
  const serialized = key ? browser.localStorage.getItem(key) : null;
  if (serialized === null) return null;
  const raw = JSON.parse(serialized);
  if (!Array.isArray(raw)) throw new Error('Étiquettes locales illisibles.');
  return cleanProfitTakerTags(raw);
}

export function writeProfitTakerTags(key, tags, browser = window) {
  if (!key) throw new Error('Identifiant de partie incompatible.');
  if (tags === null) browser.localStorage.removeItem(key);
  else browser.localStorage.setItem(key, JSON.stringify(cleanProfitTakerTags(tags)));
}

export function matchesProfitTakerTag(tags, search) {
  const expected = tagKey(search);
  return !expected || tags.some(tag => tagKey(tag) === expected);
}
