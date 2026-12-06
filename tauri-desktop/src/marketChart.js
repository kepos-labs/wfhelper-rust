const margin = 10;
const valid = value => Number.isFinite(value) && value >= 0;

export function marketChart(points, visible, width, height) {
  const start = points[0]?.time;
  const end = points.at(-1)?.time;
  const x = time => end === start ? width / 2 : margin + (width - 2 * margin) * (time - start) / (end - start);
  const values = visible.flatMap(key => points.map(point => point[key]).filter(valid));
  const low = Math.min(...values);
  const high = Math.max(...values);
  const volumeBottom = height - margin;
  const volumeHeight = height / 4;
  const priceBottom = volumeBottom - volumeHeight - margin;
  const y = price => high === low ? (margin + priceBottom) / 2 : priceBottom - (priceBottom - margin) * (price - low) / (high - low);
  const lines = visible.flatMap(key => {
    const segments = [];
    let segment;
    for (const point of points) {
      if (!valid(point[key])) {
        segment = undefined;
        continue;
      }
      if (!segment) segments.push(segment = []);
      segment.push([x(point.time), y(point[key])]);
    }
    return segments.length ? [{ key, segments }] : [];
  });
  const peak = Math.max(0, ...points.map(point => valid(point.volume) ? point.volume : 0));
  const volume = points.flatMap(point => {
    if (!valid(point.volume) || point.volume === 0) return [];
    const height = volumeHeight * point.volume / peak;
    return [{ x: x(point.time), y: volumeBottom - height, height }];
  });
  return { lines, volume };
}
