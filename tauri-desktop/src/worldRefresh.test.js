import assert from 'node:assert/strict';
import test from 'node:test';
import { createWorldRefresh, WORLD_REFRESH_MS } from './worldRefresh.js';

test('one visible feed refreshes after two minutes without notification preferences', async () => {
  let time = 0;
  let requests = 0;
  let latest;
  let finish;
  const initial = { source: 0, fissures: ['previous'] };
  const replacement = { source: 0, fissures: ['replacement'] };
  const refresh = createWorldRefresh(() => {
    requests++;
    return new Promise(resolve => { finish = resolve; });
  }, update => { latest = update; }, () => time);

  const startup = refresh(false);
  await Promise.resolve();
  finish(initial);
  await startup;
  assert.equal(latest.data, initial);
  time += WORLD_REFRESH_MS - 1;
  await refresh(false); // Same cache when switching from Dashboard to World.
  assert.equal(requests, 1);

  time++;
  const poll = refresh(false);
  const foreground = refresh(false);
  await Promise.resolve();
  assert.equal(requests, 2);
  assert.equal(latest.data, initial);
  finish(replacement);
  await Promise.all([poll, foreground]);
  assert.equal(latest.data, replacement);
  assert.equal(latest.busy, false);
});

test('a late catalogue replaces bundled Varzia packs even during the first World request', async () => {
  let latest, finish;
  const first = new Promise(resolve => { finish = resolve; });
  let calls = 0;
  const refresh = createWorldRefresh(() => ++calls === 1 ? first : { catalogReady: true, packs: 5 },
    update => { latest = update.data; });
  refresh(false);
  const ready = refresh.catalogReady();
  finish({ catalogReady: false, packs: 2 });
  await ready;
  assert.equal(latest.packs, 5);
  await refresh.catalogReady();
  assert.equal(calls, 2);
});

test('a failed refresh reports the error, retains the last feed and retries', async () => {
  let time = 0;
  let latest;
  const initial = { fissures: ['previous'] };
  const replacement = { fissures: ['replacement'] };
  const responses = [initial, new Error('Public feed unavailable'), replacement];
  const refresh = createWorldRefresh(async () => {
    const response = responses.shift();
    if (response instanceof Error) throw response;
    return response;
  }, update => { latest = update; }, () => time);

  await refresh(false);
  time += WORLD_REFRESH_MS;
  await refresh(false);
  assert.deepEqual(latest, { data: initial, busy: false, error: 'Error: Public feed unavailable' });
  time += 30_000;
  await refresh(false);
  assert.deepEqual(latest, { data: replacement, busy: false, error: '' });
});
