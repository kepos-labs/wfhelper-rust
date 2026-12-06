<script>
  import { onDestroy } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';

  let result = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let page = $state(0);
  let offer = $state.raw(null);
  let archive = $state.raw(null);
  let archivePage = $state(0);
  let message = $state('');
  let closed = false;
  const localTime = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });
  const pageSize = 20;
  const seconds = new Intl.NumberFormat('fr-FR', { minimumFractionDigits: 3, maximumFractionDigits: 3 });
  const duration = (a, b) => a != null && b != null && b >= a ? `${seconds.format((b - a) / 1000)} s` : '—';
  const statuses = {
    observed: '4 jalons et fin enregistrés',
    missing_phases: 'Fin enregistrée · jalons manquants',
    truncated: 'Journal tronqué ou fin absente',
    aborted: 'Abandon signalé',
  };

  async function replay() {
    if (busy) return;
    busy = true;
    error = message = '';
    try {
      const loaded = await invoke('replay_profit_taker_log');
      if (loaded && !closed) {
        result = loaded;
        offer = loaded.offer;
        page = 0;
      } else if (loaded?.offer) {
        void invoke('discard_profit_taker_replay', { token: loaded.offer.token }).catch(() => {});
      }
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }

  async function archiveAction(event, confirm) {
    event?.preventDefault();
    if (busy || (confirm && !offer)) return;
    busy = true;
    error = message = '';
    try {
      const loaded = confirm ? await invoke('archive_profit_taker_replay', { token: offer.token })
        : await invoke('saved_profit_taker_replays');
      if (closed) return;
      archive = loaded.rows;
      archivePage = 0;
      if (confirm) {
        offer = null;
        message = `${loaded.added} ajoutées · ${loaded.duplicates} déjà présentes · ${loaded.conflicts} conflits conservés`;
      }
    } catch (reason) { if (!closed) error = String(reason); }
    finally { busy = false; }
  }

  function discardOffer() {
    if (!offer) return;
    const token = offer.token;
    offer = null;
    void invoke('discard_profit_taker_replay', { token }).catch(() => {});
  }

  onDestroy(() => {
    closed = true;
    discardOffer();
  });
</script>

<section class="inventory-detail pt-replay" aria-labelledby="pt-replay-title">
  <h2 id="pt-replay-title">Rejeu local Profit-Taker</h2>
  <p>Le journal fournit les débuts de phase et la fin enregistrée. Les intervalles entre phases sont distincts des chronos de combat de l’historique WFHelper.</p>
  <button type="button" disabled={busy} onclick={replay}>Choisir un journal Profit-Taker…</button>
  <button type="button" disabled={busy} onclick={() => archiveAction(null, false)}>Afficher les parties archivées</button>
  <p role="status">{busy ? 'Lecture du journal…' : message || (result ? `${result.rows.length} parties relevées` : '')}</p>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
  {#if offer}
    <form aria-label="Archiver les jalons Profit-Taker" onsubmit={event => archiveAction(event, true)}>
      <p>{offer.eligible} parties datées avec quatre débuts de phase et une fin enregistrée.</p>
      <button type="submit" disabled={busy}>Archiver les jalons confirmés</button>
      <button type="button" disabled={busy} onclick={discardOffer}>Annuler l’archivage</button>
    </form>
  {/if}
  {#if archive?.length}
    <div class="inventory-table">
      <table>
        <caption>Jalons Profit-Taker archivés depuis le journal</caption>
        <thead><tr>
          <th scope="col">Fin (heure locale)</th><th scope="col">Phase 1 → 2</th><th scope="col">Phase 2 → 3</th>
          <th scope="col">Phase 3 → 4</th><th scope="col">Phase 4 → fin enregistrée</th>
        </tr></thead>
        <tbody>
          {#each archive.slice(archivePage * pageSize, (archivePage + 1) * pageSize) as item}
            <tr>
              <th scope="row"><time datetime={new Date(item.key.ended_at).toISOString()}>{localTime.format(item.key.ended_at)}</time></th>
              {#each [0, 1, 2] as mark (mark)}
                <td>{duration(item.marks_ms[mark], item.marks_ms[mark + 1])}</td>
              {/each}
              <td>{duration(item.marks_ms[3], item.key.ended_at - item.key.journal_epoch)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if archive.length > pageSize}
      <div class="inventory-pages" aria-label="Pages des parties archivées">
        <button type="button" disabled={archivePage === 0} onclick={() => archivePage--}>Précédent</button>
        <span>{archivePage + 1} / {Math.ceil(archive.length / pageSize)}</span>
        <button type="button" disabled={(archivePage + 1) * pageSize >= archive.length} onclick={() => archivePage++}>Suivant</button>
      </div>
    {/if}
  {:else if archive}
    <p>Aucune partie archivée.</p>
  {/if}
  {#if result?.rows.length}
    <div class="inventory-table">
      <table>
        <caption>Intervalles entre marqueurs du journal</caption>
        <thead><tr>
          <th scope="col">Partie</th><th scope="col">Phase 1 → 2</th><th scope="col">Phase 2 → 3</th>
          <th scope="col">Phase 3 → 4</th><th scope="col">Phase 4 → fin enregistrée</th><th scope="col">État</th>
        </tr></thead>
        <tbody>
          {#each result.rows.slice(page * pageSize, (page + 1) * pageSize) as row, index}
            <tr>
              <th scope="row">{page * pageSize + index + 1}</th>
              {#each [0, 1, 2] as mark (mark)}
                <td>{duration(row.phase_marks_ms[mark], row.phase_marks_ms[mark + 1])}</td>
              {/each}
              <td>{duration(row.phase_marks_ms[3], row.end_ms)}</td>
              <td>{statuses[row.status]}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if result.rows.length > pageSize}
      <div class="inventory-pages" aria-label="Pages du rejeu">
        <button type="button" disabled={page === 0} onclick={() => page--}>Précédent</button>
        <span>{page + 1} / {Math.ceil(result.rows.length / pageSize)}</span>
        <button type="button" disabled={(page + 1) * pageSize >= result.rows.length} onclick={() => page++}>Suivant</button>
      </div>
    {/if}
  {/if}
</section>

<style>
  .pt-replay { display: block; margin-block: 1rem; }
  .pt-replay caption { text-align: start; color: var(--muted); }
  .pt-replay td { font-variant-numeric: tabular-nums; }
</style>
