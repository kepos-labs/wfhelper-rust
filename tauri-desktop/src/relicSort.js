const compareNames = new Intl.Collator('fr', { numeric: true }).compare;

export function compareRelicRows(a, b, criterion, direction, eras) {
  const eraA = eras.indexOf(a.relic.era);
  const eraB = eras.indexOf(b.relic.era);
  const tierOrder = (eraA === -1 ? eras.length : eraA) - (eraB === -1 ? eras.length : eraB);
  const nameOrder = compareNames(a.relic.name, b.relic.name);
  const defaultOrder = tierOrder || nameOrder;

  if (criterion === 'tier') return direction * defaultOrder;
  if (criterion === 'name') return direction * nameOrder || tierOrder;

  const left = a[criterion];
  const right = b[criterion];
  if (left == null) return right == null ? defaultOrder : 1;
  if (right == null) return -1;
  return direction * (left - right) || defaultOrder;
}
