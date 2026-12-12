const valid = value => Number.isFinite(value) && value >= 0;

export function marketChart(points, visible, { left, right, priceTop, priceBase, volumeHeight }) {
  const start = points[0]?.time;
  const end = points.at(-1)?.time;
  const x = time => end === start ? (left + right) / 2 : left + (right - left) * (time - start) / (end - start);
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
  for (const { time, candle, channel } of points) {
    if (candle) {
      const [open, close, minPrice, maxPrice] = candle;
      candles.push({ x: x(time), top: y(maxPrice), bottom: y(minPrice),
        body: y(Math.max(open, close)), height: Math.max(1, Math.abs(y(open) - y(close))),
        rising: close >= open });
    }
    if (!channel) { band = null; continue; }
    if (!band) bands.push(band = { upper: [], lower: [] });
    band.upper.push([x(time), y(channel[1])]);
    band.lower.push([x(time), y(channel[0])]);
  }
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
    return [{ x: x(point.time), height }];
  });
  return {
    lines, volume, low, high, candles, peak, positions: points.map(point => x(point.time)),
    bands: bands.filter(b => b.upper.length > 1).map(b => [...b.upper, ...b.lower.reverse()].join(' ')),
  };
}
