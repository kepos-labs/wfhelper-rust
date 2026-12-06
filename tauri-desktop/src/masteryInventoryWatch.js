export function watchMasteryInventory({ snapshot, busy, probe, refresh }) {
  let running = false;
  let disposed = false;

  return {
    async poll() {
      if (running || disposed || busy()) return;
      const current = snapshot();
      running = true;
      try {
        const source = await probe();
        if (disposed || busy() || current !== snapshot() || !source || !Object.hasOwn(source, 'revision')) return;
        const revision = current?.source_revision ?? null;
        const state = revision == null
          ? 'unavailable' : current.warning ? 'previous' : 'ready';
        if (source.revision !== revision || source.state !== state) {
          await refresh();
        }
      } catch {
        // Keep the displayed snapshot and retry at the next poll.
      } finally {
        running = false;
      }
    },
    stop() {
      disposed = true;
    },
  };
}
