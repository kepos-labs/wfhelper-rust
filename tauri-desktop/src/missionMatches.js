const toleranceMs = 30_000;
const exactNode = value => typeof value === 'string' && /^[A-Za-z0-9_]{1,64}$/.test(value) ? value : null;

export function matchMissionRewards(segments, reports) {
  const unique = new Map();
  const ambiguous = new Set();
  const claimed = new Map();
  const indexed = new Map();
  const exactClaims = new Set();
  const remaining = [];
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
    const nearby = [bucket - 1, bucket, bucket + 1]
      .flatMap(value => indexed.get(`${segment.kind}:${value}`) ?? [])
      .filter(report => Math.abs(report.date - segment.ended_at) <= toleranceMs);
    const node = exactNode(segment.node);
    const exact = node ? nearby.filter(report => exactNode(report.node) === node) : [];
    if (exact.length) {
      for (const candidate of exact) exactClaims.add(candidate.id);
      if (exact.length === 1) {
        const [report] = exact;
        if (claimed.has(report.id)) ambiguous.add(report.id);
        claimed.set(report.id, segment);
        unique.set(segment, report);
      } else {
        for (const candidate of exact) ambiguous.add(candidate.id);
      }
    } else {
      remaining.push([segment, node ? nearby.filter(report => !exactNode(report.node)) : nearby]);
    }
  }
  for (const [segment, nearby] of remaining) {
    const candidates = nearby.filter(report => !exactClaims.has(report.id));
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
