import assert from 'node:assert/strict';
import { mkdtemp, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import test from 'node:test';
import { openPriceCache } from './cache.mjs';

test('restarts with the same quote and retains it on 304 and upstream failure', async () => {
  const directory = await mkdtemp(join(tmpdir(), 'wfhelper-price-cache-'));
  try {
    const path = join(directory, 'prices.json');
    let cache = await openPriceCache(path);
    const timestamp = Date.now() - 10;
    const quote = { timestamp, median: 17.5, status: 'ok', priceBasis: 'closed-volume-average-48h-v1' };
    const snapshot = { version: 1, generatedAt: timestamp, prices: { rhino_prime: quote },
      meta: { unused: true }, orderSummaries: { unused: true } };
    await cache.refresh(() => Response.json(snapshot, { headers: { etag: '"one"' } }));
    cache = await openPriceCache(path);
    assert.deepEqual(cache.current.snapshot.prices.rhino_prime, quote);
    assert.deepEqual(cache.current.snapshot.meta, {});
    await cache.refresh(tag => {
      assert.equal(tag, '"one"');
      return new Response(null, { status: 304 });
    });
    await assert.rejects(cache.refresh(() => new Response(null, { status: 429 })));
    await assert.rejects(cache.refresh(() => Response.json({ version: 1 })));
    assert.equal(cache.current.snapshot.generatedAt, timestamp);
    assert.deepEqual((await openPriceCache(path)).current.snapshot.prices.rhino_prime, quote);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});
