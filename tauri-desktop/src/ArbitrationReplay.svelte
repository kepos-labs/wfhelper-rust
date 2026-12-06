<script>
  import { invoke } from '@tauri-apps/api/core';

  let result = $state.raw(null);
  let busy = $state(false);
  let error = $state('');
  let page = $state(0);
  const pageSize = 20;
  const seconds = new Intl.NumberFormat('fr-FR', { minimumFractionDigits: 3, maximumFractionDigits: 3 });
  const duration = (start, end) => `${seconds.format((end - start) / 1000)} s`;
  const modes = { MT_SURVIVAL: 'Survie', MT_DEFENSE: 'Défense', MT_TERRITORY: 'Interception', MT_ARTIFACT: 'Perturbation' };
  const statuses = { observed: 'Fin enregistrée', truncated: 'Journal tronqué ou fin absente', aborted: 'Abandon signalé' };

  async function replay() {
    if (busy) return;
    busy = true;
    error = '';
    try {
      const loaded = await invoke('replay_arbitration_log');
      if (loaded) {
        result = loaded;
        page = 0;
      }
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }
</script>

<section class="inventory-detail arbitration-replay" aria-labelledby="arbitration-replay-title">
  <h2 id="arbitration-replay-title">Rejeu local des arbitrages</h2>
  <p>Les rotations proviennent des marqueurs du mode de mission. Leur heure est relative au début relevé dans le journal.</p>
  <button type="button" disabled={busy} onclick={replay}>Choisir un journal d’arbitrages…</button>
  <p role="status">{busy ? 'Lecture du journal…' : result ? `${result.rows.length} arbitrages relevés` : ''}</p>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
  {#if result?.rows.length}
    <div class="inventory-table">
      <table>
        <caption>Rotations et fins relevées</caption>
        <thead><tr>
          <th scope="col">Nœud</th><th scope="col">Mode</th><th scope="col">Rotations relevées</th><th scope="col">État</th>
        </tr></thead>
        <tbody>
          {#each result.rows.slice(page * pageSize, (page + 1) * pageSize) as row}
            <tr>
              <th scope="row">{row.node}</th>
              <td>{modes[row.kind] ?? row.kind}</td>
              <td>
                {#if row.rotations?.length}
                  <details>
                    <summary>{row.rotations.length}</summary>
                    <ol>{#each row.rotations as mark (mark)}<li>{duration(row.start_ms, mark)}</li>{/each}</ol>
                  </details>
                {:else}{row.rotations === null ? 'Inconnu pour ce mode' : '0'}{/if}
              </td>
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
  .arbitration-replay { display: block; margin-block: 1rem; }
  .arbitration-replay caption { text-align: start; color: var(--muted); }
</style>
