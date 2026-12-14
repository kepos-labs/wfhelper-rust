// Wiki probabilities remain authoritative. Never borrow stock from another snapshot.
export const keys = ['Intact', 'Exceptional', 'Flawless', 'Radiant'];

export function sourceRelic(name, tables, counts, planner, sameInventory = false) {
  const usePlanner = !keys.some(key => tables[key]?.length);
  return {
    name,
    era: planner?.era ?? name.split(' ')[0],
    image: planner?.image,
    vaulted: planner?.vaulted,
    counts: counts ?? (sameInventory ? planner.counts : keys.map(() => '?')),
    variants: keys.map((key, index) => {
      const known = planner?.variants?.[index]?.rewards ?? [];
      const rows = usePlanner ? known.map(r => ({ item: r.name, chance: r.chance })) : tables[key];
      if (!rows?.length) return null;
      const rewards = rows.map(({ item, chance }) => {
        const named = known.filter(reward => reward.name === item);
        const matches = named.length > 1 ? named.filter(reward => reward.chance === chance) : named;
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
