import { dayKey } from './historyDates.js';

const alphabetic = new Intl.Collator('fr-FR');

export function rewardSummary(rows) {
  const rewards = new Map();
  for (const row of rows) {
    // Rust's mission parser emits each reward identity at most once per report.
    for (const item of row.items ?? []) {
      let total = rewards.get(item.key);
      if (!total) {
        total = { key: item.key, name: item.name, quantity: 0n, reports: 0 };
        rewards.set(item.key, total);
      }
      total.quantity += BigInt(item.quantity);
      total.reports++;
    }
  }
  return [...rewards.values()].sort((a, b) => a.quantity !== b.quantity
    ? a.quantity > b.quantity ? -1 : 1
    : alphabetic.compare(a.name, b.name) || alphabetic.compare(a.key, b.key));
}

export function withReward(rows, key) {
  return key ? rows.filter(row => row.items?.some(item => item.key === key)) : rows;
}

export function missionRewardSource(item) {
  const name = typeof item?.name === 'string' ? item.name.trim() : '';
  const key = item?.key;
  if (!name || new TextEncoder().encode(name).length > 480
    || typeof key !== 'string' || !/^\/Lotus(?:\/[A-Za-z0-9._-]+)+$/.test(key) || key.length > 256) return null;
  return { id: key, name };
}

export function missionHistoryOverview(rows, localDay) {
  let latest = null;
  let today = 0n;
  for (const row of rows) {
    if (!latest || row.date > latest.date) latest = row;
    if (dayKey(new Date(row.date)) === localDay) today += BigInt(row.count);
  }
  return { latest, records: rows.length, today };
}
