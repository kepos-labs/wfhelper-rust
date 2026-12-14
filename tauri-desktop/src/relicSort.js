const compareNames = new Intl.Collator('fr', { numeric: true }).compare;
const rarityRanks = new Map([['common', 0], ['uncommon', 1], ['rare', 2]]);

export function sortRelicRewards(rewards = []) {
  const rank = (reward) => rarityRanks.get(reward.rarity?.toLowerCase()) ?? 3;
  return rewards.toSorted((a, b) => rank(a) - rank(b) || (b.chance ?? 0) - (a.chance ?? 0));
}

export function relicCount(relic, refinement) {
  return typeof refinement === 'number'
    ? relic.counts[refinement] ?? 0
    : relic.counts.reduce((sum, count) => sum + count, 0) + (relic.other ?? 0);
}

export function matchesRelicRefinement(relic, refinement) {
  return typeof refinement !== 'number' || Boolean(relic.variants[refinement]);
}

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
