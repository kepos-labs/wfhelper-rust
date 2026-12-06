export function rewardChance(chance, players) {
  return 100 * (1 - (1 - chance / 100) ** players);
}

function rewardDistribution(drops, players, value) {
  const outcomes = drops.map((reward) => ({ chance: reward.chance, value: value(reward) }));
  const total = outcomes.reduce((sum, reward) => sum + reward.chance, 0);
  if (Math.abs(total - 100) > 0.1 || outcomes.some((reward) => reward.value == null)) {
    return { outcomes, weights: null, mean: null };
  }
  const chanceByValue = new Map();
  for (const reward of outcomes) {
    chanceByValue.set(reward.value, (chanceByValue.get(reward.value) ?? 0) + reward.chance);
  }
  const weights = new Map();
  let cumulative = 0;
  let previous = 0;
  let mean = 0;
  for (const [amount, chance] of [...chanceByValue].sort(([a], [b]) => a - b)) {
    cumulative += chance;
    const current = (Math.min(cumulative, total) / total) ** players;
    const probability = current - previous;
    mean += amount * probability;
    // At equal value, each reward gets its share of the best-value rolls.
    weights.set(amount, chance > 0 ? probability / chance : 0);
    previous = current;
  }
  return { outcomes, weights, mean };
}

export function expectedValue(drops, players, value) {
  return rewardDistribution(drops, players, value).mean;
}

export function rewardValueBreakdown(drops, players, value) {
  const { outcomes, weights, mean } = rewardDistribution(drops, players, value);
  const contributions = outcomes.map(({ chance, value }) => {
    if (weights) return value * chance * weights.get(value);
    return players === 1 && value != null ? value * chance / 100 : null;
  });
  return { total: mean, contributions };
}

export function ducatsPerPlat(ducats, platinum) {
  return ducats !== null && platinum > 0 ? ducats / platinum : null;
}
