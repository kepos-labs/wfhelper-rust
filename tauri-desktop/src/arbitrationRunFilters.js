const meets = (value, threshold) => threshold == null
  || (Number.isFinite(value) && Number.isFinite(threshold) && threshold >= 0 && value >= threshold);

export function matchesArbitrationRuns(run, filters) {
  return (!run.duplicate || filters.showDuplicates)
    && (filters.source === 'all' || run.source === filters.source)
    && meets(run.vitus, filters.vitus)
    && meets(run.rotations, filters.rotations)
    && meets(run.duration, filters.minutes == null ? null : filters.minutes * 60);
}

export function eligibleArbitrationRun(run) {
  return !run.truncated && !run.duplicate;
}
