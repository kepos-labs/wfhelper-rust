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
  let archiveMessage = $state('');
  let closed = false;
  const localTime = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });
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
      if (loaded && !closed) {
        result = loaded;
        offer = loaded.offer;
        page = 0;
      } else if (loaded?.offer) {
        void invoke('discard_arbitration_replay', { token: loaded.offer.token }).catch(() => {});
      }
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }

  async function archiveAction(event, confirm) {
    event?.preventDefault();
    if (busy || (confirm && !offer)) return;
    busy = true;
    error = archiveMessage = '';
    try {
      const loaded = confirm
        ? await invoke('archive_arbitration_replay', { token: offer.token })
        : await invoke('saved_arbitration_replays');
      if (closed) return;
      archive = loaded.rows;
      archivePage = 0;
      if (confirm) {
        offer = null;
        archiveMessage = `${loaded.added} ajoutés · ${loaded.duplicates} déjà présents · ${loaded.conflicts} conflits conservés`;
      }
    } catch (reason) { if (!closed) error = String(reason); }
    finally { busy = false; }
  }

  function discardOffer() {
    if (!offer) return;
    const token = offer.token;
    offer = null;
    void invoke('discard_arbitration_replay', { token }).catch(() => {});
  }

  onDestroy(() => {
    closed = true;
    discardOffer();
  });
</script>

<section class="inventory-detail arbitration-replay" aria-labelledby="arbitration-replay-title">
  <h2 id="arbitration-replay-title">Rejeu local des arbitrages</h2>
  <p>Les rotations proviennent des marqueurs du mode de mission. Leur heure est relative au début relevé dans le journal.</p>
  <button type="button" disabled={busy} onclick={replay}>Choisir un journal d’arbitrages…</button>
  <button type="button" disabled={busy} onclick={() => archiveAction(null, false)}>Afficher les arbitrages archivés</button>
  <p role="status">{busy ? 'Lecture du journal…' : archiveMessage || (result ? `${result.rows.length} arbitrages relevés` : '')}</p>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
  {#if offer}
    <form aria-label="Archiver les rotations relevées" onsubmit={event => archiveAction(event, true)}>
      <p>{offer.eligible} arbitrages datés ont une fin et au moins une rotation confirmées.</p>
      <button type="submit" disabled={busy}>Archiver les rotations confirmées</button>
      <button type="button" disabled={busy} onclick={discardOffer}>Annuler l’archivage</button>
    </form>
  {/if}
  {#if archive?.length}
    <div class="inventory-table">
      <table>
        <caption>Arbitrages archivés depuis le journal</caption>
        <thead><tr><th scope="col">Nœud</th><th scope="col">Fin (heure locale)</th><th scope="col">Mode</th><th scope="col">Rotations enregistrées</th></tr></thead>
        <tbody>
          {#each archive.slice(archivePage * pageSize, (archivePage + 1) * pageSize) as item}
            <tr>
              <th scope="row">{item.key.node}</th>
              <td><time datetime={new Date(item.key.ended_at).toISOString()}>{localTime.format(item.key.ended_at)}</time></td>
              <td>{modes[item.key.kind] ?? item.key.kind}</td>
              <td><details><summary>{item.offsets_ms.length}</summary>
                <ol>{#each item.offsets_ms as offset (offset)}<li>{duration(0, offset)}</li>{/each}</ol>
              </details></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if archive.length > pageSize}
      <div class="inventory-pages" aria-label="Pages des arbitrages archivés">
        <button type="button" disabled={archivePage === 0} onclick={() => archivePage--}>Précédent</button>
        <span>{archivePage + 1} / {Math.ceil(archive.length / pageSize)}</span>
        <button type="button" disabled={(archivePage + 1) * pageSize >= archive.length} onclick={() => archivePage++}>Suivant</button>
      </div>
    {/if}
  {:else if archive}
    <p>Aucun arbitrage archivé.</p>
  {/if}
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
