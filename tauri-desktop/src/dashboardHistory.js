export function latestHistoryRows(history, limit = 1) {
  return (history?.rows ?? []).filter(({ date }) => Number.isSafeInteger(date) && date > 0 && date <= 8.64e15)
    .sort((a, b) => b.date - a.date).slice(0, limit);
}

export function arbitrationOutcome(run) {
  if (run.truncated) return 'Journal incomplet';
  if (run.aborted) return 'Abandonné';
  if (run.bugged) return 'Incident signalé';
  if (run.complete) return 'Terminé';
  return null;
}
