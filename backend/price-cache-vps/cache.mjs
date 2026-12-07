import { mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';

const BASIS = 'closed-volume-average-48h-v1';
const MAX_BYTES = 8 * 1024 * 1024;
const MAX_AGE = 30 * 24 * 60 * 60 * 1000;

export function compactSnapshot(raw, now = Date.now()) {
  const { version, generatedAt, prices } = raw ?? {};
  if (version !== 1 || !Number.isSafeInteger(generatedAt) ||
      generatedAt < now - MAX_AGE || generatedAt > now + 300_000 ||
      !prices || typeof prices !== 'object' || Array.isArray(prices)) {
    throw new Error('Invalid WFHelper snapshot');
  }
  const entries = Object.entries(prices);
  if (entries.length > 30_000) throw new Error('Too many prices');
  const valid = entries.filter(([slug, row]) =>
    /^[a-z0-9_][a-z0-9_:-]{0,199}$/.test(slug) && row?.priceBasis === BASIS &&
    Number.isSafeInteger(row.timestamp) && row.timestamp > 0 && row.timestamp <= now &&
    ((row.status === 'ok' && Number.isFinite(row.median) && row.median > 0) ||
      (row.status === 'no_data' && row.median === null)));
  if (valid.length === 0) throw new Error('Snapshot has no compatible prices');
  return { version, generatedAt, prices: Object.fromEntries(valid), meta: {}, orderSummaries: {} };
}

async function boundedJson(response) {
  const chunks = [];
  let size = 0;
  for await (const chunk of response.body) {
    size += chunk.length;
    if (size > MAX_BYTES) throw new Error('Snapshot exceeds size limit');
    chunks.push(chunk);
  }
  return JSON.parse(Buffer.concat(chunks).toString('utf8'));
}

export async function openPriceCache(path) {
  let stored;
  try {
    const raw = JSON.parse(await readFile(path, 'utf8'));
    const now = Date.now();
    const checkedAt = Number.isSafeInteger(raw.checkedAt) && raw.checkedAt > 0 && raw.checkedAt <= now
      ? raw.checkedAt : null;
    stored = { snapshot: compactSnapshot(raw.snapshot, now), etag: raw.etag, checkedAt };
  } catch (error) {
    if (error.code && error.code !== 'ENOENT') throw error;
  }
  async function save(next) {
    await mkdir(dirname(path), { recursive: true });
    await writeFile(`${path}.next`, JSON.stringify(next), { mode: 0o600 });
    await rename(`${path}.next`, path);
    stored = next;
  }
  return {
    get current() { return stored; },
    async refresh(fetchSnapshot) {
      const response = await fetchSnapshot(stored?.etag);
      if (response.status === 304 && stored) {
        await save({ ...stored, checkedAt: Date.now() });
        return false;
      }
      if (response.status !== 200 || !response.body) {
        await response.body?.cancel();
        throw new Error(`Upstream HTTP ${response.status}`);
      }
      const snapshot = compactSnapshot(await boundedJson(response));
      if (stored && snapshot.generatedAt < stored.snapshot.generatedAt) {
        throw new Error('Upstream snapshot moved backwards');
      }
      await save({ snapshot, etag: response.headers.get('etag'), checkedAt: Date.now() });
      return true;
    },
  };
}
