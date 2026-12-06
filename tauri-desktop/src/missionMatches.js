const toleranceMs = 30_000;

export function matchMissionRewards(segments, reports) {
  const unique = new Map();
  const ambiguous = new Set();
  const claimed = new Map();
  const indexed = new Map();
  for (const report of reports) {
    if (!report.type || report.count !== '1' || !Number.isSafeInteger(report.date)) continue;
    const bucket = Math.floor(report.date / toleranceMs);
    const key = `${report.type}:${bucket}`;
    if (!indexed.has(key)) indexed.set(key, []);
    indexed.get(key).push(report);
  }
  for (const segment of segments) {
    if (segment.outcome !== 'committed' || !Number.isSafeInteger(segment.ended_at)) continue;
    const bucket = Math.floor(segment.ended_at / toleranceMs);
    const candidates = [bucket - 1, bucket, bucket + 1]
      .flatMap(value => indexed.get(`${segment.kind}:${value}`) ?? [])
      .filter(report => Math.abs(report.date - segment.ended_at) <= toleranceMs);
    if (candidates.length > 1) {
      for (const candidate of candidates) ambiguous.add(candidate.id);
      continue;
    }
    if (!candidates.length) continue;
    const [report] = candidates;
    if (claimed.has(report.id)) ambiguous.add(report.id);
    claimed.set(report.id, segment);
    unique.set(segment, report);
  }
  for (const [segment, report] of unique) {
    if (ambiguous.has(report.id)) unique.delete(segment);
  }
  return unique;
}
