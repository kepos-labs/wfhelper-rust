import { get as httpGet } from 'node:http';
import { get as httpsGet } from 'node:https';
import { performance } from 'node:perf_hooks';
import { gunzipSync } from 'node:zlib';

const official = 'https://api.wfhelper.com/v1/snapshot?client=closed-average-v3';
const [pilot, count = '1', baseline = official] = process.argv.slice(2);
const samples = Number(count);
if (!pilot || !Number.isInteger(samples) || samples < 1 || samples > 20 ||
    (new URL(baseline).hostname === 'api.wfhelper.com' && samples > 1)) {
  throw new Error('Usage: node measure-transfer.mjs PILOT_URL [samples] [BASELINE_URL]. Use one sample against the public origin.');
}

function fetchSnapshot(url, etag) {
  const endpoint = new URL(url);
  const get = endpoint.protocol === 'https:' ? httpsGet : httpGet;
  const start = performance.now();
  return new Promise((resolve, reject) => {
    const request = get(endpoint, { headers: {
      'accept-encoding': 'gzip',
      'user-agent': 'WFHelper-Rust-PricePilot/0.1 (+https://github.com/kepos-labs/wfhelper-rust)',
      'x-wfhelper-client': 'WFHelper-Rust/0.1.2',
      ...(etag ? { 'if-none-match': etag } : {}),
    } }, response => {
      const firstByte = performance.now();
      const chunks = [];
      let size = 0;
      response.on('data', chunk => {
        size += chunk.length;
        if (size > 8 * 1024 * 1024) request.destroy(new Error('Snapshot exceeds size limit'));
        else chunks.push(chunk);
      });
      response.on('error', reject);
      response.on('end', () => resolve({
        status: response.statusCode,
        headers: response.headers,
        body: Buffer.concat(chunks),
        bytes: size,
        firstByteMs: Math.round(firstByte - start),
        totalMs: Math.round(performance.now() - start),
      }));
    });
    request.setTimeout(12_000, () => request.destroy(new Error('Snapshot request timed out')));
    request.on('error', reject);
  });
}

function decode(sample) {
  if (sample.status !== 200) throw new Error(`Snapshot HTTP ${sample.status}` +
    (sample.headers['retry-after'] ? ` (Retry-After: ${sample.headers['retry-after']})` : ''));
  const body = sample.headers['content-encoding'] === 'gzip' ? gunzipSync(sample.body) : sample.body;
  return JSON.parse(body.toString('utf8'));
}

const sides = [{ url: baseline, cold: [], warm: [] }, { url: pilot, cold: [], warm: [] }];
for (let index = 0; index < samples; index++) {
  for (const side of index % 2 ? [...sides].reverse() : sides) {
    const cold = await fetchSnapshot(side.url);
    side.snapshot = decode(cold);
    side.cold.push(cold);
    if (cold.headers.etag) side.warm.push(await fetchSnapshot(side.url, cold.headers.etag));
  }
}

const median = values => {
  const ordered = [...values].sort((a, b) => a - b);
  const midpoint = Math.floor(ordered.length / 2);
  return ordered.length % 2 ? ordered[midpoint] : (ordered[midpoint - 1] + ordered[midpoint]) / 2;
};
function summary(rows) {
  return rows.length ? {
    samples: rows.length, statuses: rows.map(row => row.status),
    bytes: median(rows.map(row => row.bytes)),
    firstByteMs: median(rows.map(row => row.firstByteMs)),
    totalMs: median(rows.map(row => row.totalMs)),
  } : null;
}

const [origin, cache] = sides;
const sameGeneration = origin.snapshot.generatedAt === cache.snapshot.generatedAt;
const prices = Object.entries(cache.snapshot.prices);
const changed = sameGeneration ? prices.filter(([slug, price]) => {
  const original = origin.snapshot.prices[slug];
  return ['median', 'timestamp', 'status', 'priceBasis'].some(field => original?.[field] !== price[field]);
}).length : null;
console.log(JSON.stringify({
  upstream: { cold: summary(origin.cold), conditional: summary(origin.warm), generation: origin.snapshot.generatedAt },
  pilot: { cold: summary(cache.cold), conditional: summary(cache.warm), generation: cache.snapshot.generatedAt },
  sameGeneration, comparedPrices: sameGeneration ? prices.length : 0, changed,
}, null, 2));
if (changed) process.exitCode = 1;
