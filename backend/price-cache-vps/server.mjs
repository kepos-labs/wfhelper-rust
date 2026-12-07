import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { gzipSync } from 'node:zlib';
import { openPriceCache } from './cache.mjs';

const upstream = 'https://api.wfhelper.com/v1/snapshot?client=closed-average-v3';
const client = 'WFHelper-Rust-PricePilot/0.1 (+https://github.com/kepos-labs/wfhelper-rust)';
const cache = await openPriceCache(process.env.WFHELPER_PRICE_CACHE_PATH ?? './data/prices.json');
const intervalMs = 4 * 60 * 60 * 1000;

async function refresh() {
  try {
    await cache.refresh(etag => fetch(upstream, {
      redirect: 'error',
      signal: AbortSignal.timeout(20_000),
      headers: { accept: 'application/json', 'user-agent': client, 'x-wfhelper-client': client,
        ...(etag ? { 'if-none-match': etag } : {}) },
    }));
  } catch (error) {
    console.error(`Price refresh failed: ${error.message}`);
  } finally {
    setTimeout(refresh, intervalMs);
  }
}

let lastSnapshot;
let payload;
let compressed;
let etag;
let gzipEtag;
createServer((request, response) => {
  if (request.method !== 'GET' || request.url?.split('?')[0] !== '/v1/snapshot') {
    response.writeHead(404).end();
    return;
  }
  const { snapshot, checkedAt } = cache.current ?? {};
  if (!snapshot) {
    response.writeHead(503, { 'retry-after': '60' }).end();
    return;
  }
  if (snapshot !== lastSnapshot) {
    payload = JSON.stringify(snapshot);
    compressed = gzipSync(payload);
    etag = '"' + createHash('sha256').update(payload).digest('hex') + '"';
    gzipEtag = '"' + createHash('sha256').update(compressed).digest('hex') + '"';
    lastSnapshot = snapshot;
  }
  const gzip = /(?:^|,)\s*gzip\s*(?:,|$)/i.test(request.headers['accept-encoding'] ?? '');
  const validator = gzip ? gzipEtag : etag;
  const headers = { etag: validator, vary: 'Accept-Encoding', 'cache-control': 'private, max-age=300',
    'x-wfhelper-snapshot-at': new Date(snapshot.generatedAt).toISOString(),
    ...(checkedAt ? { 'x-wfhelper-upstream-checked-at': new Date(checkedAt).toISOString() } : {}),
    'content-type': 'application/json', ...(gzip ? { 'content-encoding': 'gzip' } : {}) };
  if (request.headers['if-none-match'] === validator) {
    response.writeHead(304, headers).end();
  } else {
    response.writeHead(200, headers).end(gzip ? compressed : payload);
  }
}).listen(Number(process.env.WFHELPER_PRICE_PORT ?? 8789), '127.0.0.1');
void refresh();
