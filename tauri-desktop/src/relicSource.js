// Wiki probabilities remain authoritative. Never borrow stock from another snapshot.
export const keys = ['Intact', 'Exceptional', 'Flawless', 'Radiant'];

export function sourceRelic(name, tables, counts, planner, sameInventory = false) {
  return {
    name,
    vaulted: planner?.vaulted,
    counts: counts ?? (sameInventory ? planner.counts : keys.map(() => '?')),
    variants: keys.map((key, index) => {
      if (!tables[key]?.length) return null;
      const known = planner?.variants[index]?.rewards ?? [];
      const rewards = tables[key].map(({ item, chance }) => {
        const matches = known.filter(reward => reward.name === item);
        if (matches.length !== 1) return { name: item, chance };
        const reward = matches[0];
        return { ...reward, chance, ...(sameInventory ? {} : {
          owned: null, goal_missing: null, mastery_missing: null,
        }) };
      });
      return { rewards };
    }),
  };
}
