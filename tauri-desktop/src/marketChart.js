const valid = value => Number.isFinite(value) && value >= 0;

export function marketChart(points, visible, { left, right, priceTop, priceBase, volumeHeight }) {
  // MarketBrowseStats allocates one slot per observation, including sparse periods.
  const positions = points.map((_, index) => points.length === 1 ? (left + right) / 2
    : left + (right - left) * index / (points.length - 1));
  const values = visible.flatMap(key => points.map(point => point[key]).filter(valid));
  // Electron MarketBrowseStats keeps one scale even when layers are hidden.
  for (const point of points) {
    if (point.candle) values.push(...point.candle);
    if (point.channel) values.push(...point.channel);
  }
  const min = values.length ? Math.min(...values) : 0;
  const max = values.length ? Math.max(...values) : 0;
  const pad = max > min ? (max - min) * .08 : Math.max(1, max * .05);
  const low = Math.max(0, min - pad);
  const high = max + pad;
  const y = price => priceBase - (priceBase - priceTop) * (price - low) / (high - low);
  const candles = [];
  const bands = [];
  let band;
  for (const [index, { candle, channel }] of points.entries()) {
    const x = positions[index];
    if (candle) {
      const [open, close, minPrice, maxPrice] = candle;
      candles.push({ x, top: y(maxPrice), bottom: y(minPrice),
        body: y(Math.max(open, close)), height: Math.max(1, Math.abs(y(open) - y(close))),
        rising: close >= open });
    }
    if (!channel) { band = null; continue; }
    if (!band) bands.push(band = { upper: [], lower: [] });
    band.upper.push([x, y(channel[1])]);
    band.lower.push([x, y(channel[0])]);
  }
  const lines = visible.flatMap(key => {
    const segments = [];
    let segment;
    for (const [index, point] of points.entries()) {
      if (!valid(point[key])) {
        segment = undefined;
        continue;
      }
      if (!segment) segments.push(segment = []);
      segment.push([positions[index], y(point[key])]);
    }
    return segments.length ? [{ key, segments }] : [];
  });
  const peak = Math.max(0, ...points.map(point => valid(point.volume) ? point.volume : 0));
  const volume = points.flatMap((point, index) => {
    if (!valid(point.volume) || point.volume === 0) return [];
    const height = volumeHeight * point.volume / peak;
    return [{ x: positions[index], height }];
  });
  return {
    lines, volume, low, high, candles, peak, positions,
    bands: bands.filter(b => b.upper.length > 1).map(b => [...b.upper, ...b.lower.reverse()].join(' ')),
  };
}
