const knownXp = value => Number.isSafeInteger(value) && value >= 0;

export function sumMasteryXp(values) {
  let known = 0;
  let unknown = 0;
  for (const value of values) {
    if (knownXp(value) && Number.isSafeInteger(known + value)) known += value;
    else unknown++;
  }
  return { known, unknown };
}

export function masteryProjection(account, attainable, trusted = true) {
  if (!trusted || !knownXp(account?.rank) || !knownXp(account?.banked_rank)) return null;
  const banked = account.banked_rank;
  return { banked, pending: banked - account.rank, projected: attainable > banked ? attainable : null };
}
