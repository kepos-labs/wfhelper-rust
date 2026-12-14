import { dayKey } from './historyDates.js';

export function localSession(history, now = new Date()) {
  if (history?.basis !== 'Jours locaux') return null;
  const today = dayKey(now);
  return history.rows.find(row => row.date === today) ?? null;
}
