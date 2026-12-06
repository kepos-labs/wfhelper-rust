export function dayKey(date, utc = false) {
  const [year, month, day] = utc
    ? [date.getUTCFullYear(), date.getUTCMonth() + 1, date.getUTCDate()]
    : [date.getFullYear(), date.getMonth() + 1, date.getDate()];
  return [String(year).padStart(4, '0'), String(month).padStart(2, '0'), String(day).padStart(2, '0')].join('-');
}

export function historyRange(preset, now = new Date(), utc = false) {
  if (preset === 'all') return { from: '', to: '' };
  const to = dayKey(now, utc);
  const year = Number(to.slice(0, 4));
  if (preset === 'lastYear') return { from: `${year - 1}-01-01`, to: `${year - 1}-12-31` };
  if (preset === 'ytd') return { from: `${year}-01-01`, to };

  // Subtract whole calendar days from the day key, independent of DST.
  const first = new Date(`${to}T00:00:00Z`);
  first.setUTCDate(first.getUTCDate() - (preset - 1));
  return { from: dayKey(first, true), to };
}

export function dayInRange(day, from, to) {
  return (!from || day >= from) && (!to || day <= to);
}
