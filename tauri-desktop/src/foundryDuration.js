const units = [
  ['days', 86400, 'j'],
  ['hours', 3600, 'h'],
  ['minutes', 60, 'min'],
  ['seconds', 1, 's'],
];
const localized = typeof Intl.DurationFormat === 'function'
  ? new Intl.DurationFormat('fr-FR', { style: 'short' }) : null;

export function foundryDuration(totalSeconds) {
  if (totalSeconds === null || totalSeconds === undefined) return null;
  let seconds = BigInt(totalSeconds);
  if (seconds === 0n) return 'Instantanée';
  const parts = {};
  const fallback = [];
  for (const [unit, scale, label] of units) {
    const count = seconds / BigInt(scale);
    seconds %= BigInt(scale);
    if (count) {
      parts[unit] = Number(count);
      fallback.push(`${count} ${label}`);
    }
  }
  return localized ? localized.format(parts) : fallback.join(' ');
}
