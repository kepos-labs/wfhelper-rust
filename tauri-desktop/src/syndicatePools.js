// WFHelper uses the mastery-rank-zero cap for every reputation bin.
const baseDailyCap = 16_000;

function validBalance(value, cap) {
  return Number.isSafeInteger(cap) && cap > 0
    && Number.isSafeInteger(value) && value >= 0 && value <= cap;
}

export function dailyPools(rows, cap) {
  const pools = new Map();
  for (const row of rows) {
    let pool = pools.get(row.dailyBin);
    if (!pool) {
      pool = { id: row.dailyBin, tags: [], names: [], balances: new Set() };
      pools.set(row.dailyBin, pool);
    }
    pool.tags.push(row.tag);
    pool.names.push(row.name);
    if (row.daily != null) pool.balances.add(row.daily);
  }
  return [...pools.values()].map(({ balances, ...pool }) => {
    const [value] = balances;
    const observed = Number.isSafeInteger(value) && value >= 0;
    const remaining = balances.size === 1 && observed
      && (cap == null || validBalance(value, cap)) ? value : null;
    const used = remaining === null || cap == null ? null : cap - remaining;
    return { ...pool, remaining, used };
  });
}

export function estimateAdditionalDays(needed, remaining, cap) {
  if (!Number.isSafeInteger(needed) || needed < 0) return null;
  if (cap == null) {
    const observed = Number.isSafeInteger(remaining) && remaining >= 0;
    const afterToday = Math.max(0, needed - (observed ? remaining : 0));
    if (afterToday === 0) return [0, 0];
    // Future days can use at least the base cap or the larger measured balance.
    const minimumCap = Math.max(baseDailyCap, observed ? remaining : 0);
    return [observed ? 1 : 0, Math.ceil(afterToday / minimumCap)];
  }
  if (!Number.isSafeInteger(cap) || cap <= 0) return null;
  const days = (today) => Math.ceil(Math.max(0, needed - today) / cap);
  if (!validBalance(remaining, cap)) return [days(cap), days(0)];
  const estimate = days(remaining);
  return [estimate, estimate];
}
