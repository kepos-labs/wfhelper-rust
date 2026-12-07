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
    assert(cache.current.checkedAt >= timestamp);
    await cache.refresh(tag => {
      assert.equal(tag, '"one"');
      return new Response(null, { status: 304 });
    });
    const lastSuccess = cache.current.checkedAt;
    assert.equal((await openPriceCache(path)).current.checkedAt, lastSuccess);
    await assert.rejects(cache.refresh(() => new Response(null, { status: 429 })));
    await assert.rejects(cache.refresh(() => Response.json({ version: 1 })));
    assert.equal(cache.current.checkedAt, lastSuccess);
    assert.equal(cache.current.snapshot.generatedAt, timestamp);
    assert.deepEqual((await openPriceCache(path)).current.snapshot.prices.rhino_prime, quote);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test('rejects a stale generation and a response larger than the cache limit', async t => {
  const directory = await mkdtemp(join(tmpdir(), 'wfhelper-price-cache-'));
  t.after(() => rm(directory, { recursive: true, force: true }));
  const path = join(directory, 'prices.json');
  const cache = await openPriceCache(path);
  const now = Date.now();
  const prices = { rhino_prime: { timestamp: now, median: 18, status: 'ok',
    priceBasis: 'closed-volume-average-48h-v1' } };
  await cache.refresh(() => Response.json({ version: 1, generatedAt: now, prices }));

  const stale = now - 31 * 24 * 60 * 60 * 1000;
  await assert.rejects(cache.refresh(() => Response.json({ version: 1, generatedAt: stale, prices })),
    /Invalid WFHelper snapshot/);
  const tooLarge = new ReadableStream({
    start(controller) {
      controller.enqueue(new Uint8Array(8 * 1024 * 1024));
      controller.enqueue(new Uint8Array(1));
      controller.close();
    },
  });
  await assert.rejects(cache.refresh(() => new Response(tooLarge)), /Snapshot exceeds size limit/);

  assert.equal(cache.current.snapshot.generatedAt, now);
  assert.deepEqual((await openPriceCache(path)).current.snapshot.prices, prices);
});
