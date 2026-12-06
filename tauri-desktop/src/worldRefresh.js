export const WORLD_POLL_MS = 30_000;
export const WORLD_REFRESH_MS = 120_000;
export const WORLD_ALERT_REFRESH_MS = 5 * 60_000;

export function createWorldRefresh(fetchSnapshot, publish, now = Date.now) {
  let data = null;
  let error = '';
  let lastSuccess = null;
  let pending = null;

  return function refresh(force, maxAge = WORLD_REFRESH_MS) {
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
  };
}
