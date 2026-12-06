<script>
  import { invoke } from '@tauri-apps/api/core';

  let result = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let page = $state(0);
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
    error = '';
    try {
      const loaded = await invoke('replay_profit_taker_log');
      if (loaded) {
        result = loaded;
        page = 0;
      }
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }
</script>

<section class="inventory-detail pt-replay" aria-labelledby="pt-replay-title">
  <h2 id="pt-replay-title">Rejeu local Profit-Taker</h2>
  <p>Le journal fournit les débuts de phase et la fin enregistrée. Les intervalles entre phases sont distincts des chronos de combat de l’historique WFHelper.</p>
  <button type="button" disabled={busy} onclick={replay}>Choisir un journal Profit-Taker…</button>
  <p role="status">{busy ? 'Lecture du journal…' : result ? `${result.rows.length} parties relevées` : ''}</p>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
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
