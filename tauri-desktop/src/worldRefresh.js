export const WORLD_POLL_MS = 30_000;
export const WORLD_REFRESH_MS = 120_000;
export const WORLD_ALERT_REFRESH_MS = 5 * 60_000;

export function createWorldRefresh(fetchSnapshot, publish, now = Date.now) {
  let data = null;
  let error = '';
  let lastSuccess = null;
  let pending = null;

  function refresh(force, maxAge = WORLD_REFRESH_MS) {
    if (pending) return pending;
    const age = lastSuccess === null ? Infinity : now() - lastSuccess;
    if (!force && age >= 0 && age < maxAge) return;

    pending = Promise.resolve().then(fetchSnapshot).then(snapshot => {
      data = snapshot;
      lastSuccess = now();
      error = '';
    }).catch(reason => {
      error = String(reason);
    }).finally(() => {
      pending = null;
      publish({ data, error, busy: false });
    });
    publish({ data, error, busy: true });
    return pending;
  }

  // The first World response may have used bundled Varzia packs while the
  // signed catalogue was still loading. Wait for any in-flight projection.
  refresh.catalogReady = async () => {
    if (pending) await pending;
    if (data?.catalogReady === false) return refresh(true);
  };
  return refresh;
}
