export function resolveSacrificeStock(selection, snapshot, totals, sourceUncertain) {
  const { item, tag, level } = selection;
  const candidates = tag == null ? totals : snapshot?.rows.find(row => row.tag === tag)
    ?.steps.find(step => step.level === level)?.items;
  const current = candidates?.find(candidate => candidate.id === item.id);
  return {
    item: current ?? item,
    fresh: Boolean(snapshot?.revision && !snapshot.warning && !sourceUncertain && current),
  };
}
