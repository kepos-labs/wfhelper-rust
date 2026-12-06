export function inventorySetProgress(components) {
  let missingTypes = 0;
  const parts = components.map((part) => {
    const owned = BigInt(part.owned);
    const required = BigInt(part.required);
    const missing = owned < required ? required - owned : 0n;
    if (missing > 0n) missingTypes++;
    return { ...part, owned, required, missing };
  });
  return { parts, missingTypes };
}

export function compareInventorySetProgress(a, b) {
  if (a.missingTypes === b.missingTypes) return 0;
  if (!a.missingTypes) return 1;
  if (!b.missingTypes) return -1;
  return a.missingTypes - b.missingTypes;
}
