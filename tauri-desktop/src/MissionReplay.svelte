<script>
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import { matchMissionRewards } from './missionMatches.js';

  let { rewardReports = [] } = $props();

  let replay = $state.raw(null);
  const matches = $derived(matchMissionRewards(replay?.rows ?? [], rewardReports));
  let busy = $state(false);
  let error = $state('');
  let page = $state(0);
  let followed = $state('');
  let warning = $state('');
  let seen = null;
  let pendingPoll = false;
  let revision = 0;
  let destroyed = false;
  const pageSize = 30;
  const format = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 2 });
  const outcome = {
    committed: 'Fin enregistrée', aborted: 'Abandon', reset: 'Journal réinitialisé',
    interrupted: 'Autre mission détectée', open: 'Fin absente du journal',
  };

  function applyFollow(report) {
    followed = report?.filename ?? '';
    seen = report?.revision ?? null;
    warning = report?.warning ? 'Dernier relevé conservé · ' + report.warning : '';
    if (report?.snapshot) {
      replay = { filename: report.filename, rows: report.snapshot.rows };
      page = Math.min(page, Math.max(0, Math.ceil(replay.rows.length / pageSize) - 1));
    }
  }

  async function poll() {
    if (busy || pendingPoll) return;
    pendingPoll = true;
    const request = revision;
    try {
      const report = await invoke('poll_mission_log', { seen });
      if (!destroyed && request === revision) applyFollow(report);
    } catch (reason) {
      if (!destroyed && request === revision) warning = String(reason);
    } finally { pendingPoll = false; }
  }

  onMount(() => {
    void poll();
    const timer = setInterval(poll, 4000);
    return () => { destroyed = true; clearInterval(timer); };
  });

  async function changeFollow(stop) {
    if (busy) return;
    busy = true;
    revision++;
    error = '';
    try {
      if (stop) {
        await invoke('stop_mission_log');
        applyFollow(null);
      } else {
        const report = await invoke('choose_mission_log');
        if (report && !destroyed) { page = 0; applyFollow(report); }
      }
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }

  async function openReplay() {
    if (busy) return;
    busy = true;
    revision++;
    error = '';
    try {
      const selected = await invoke('replay_mission_log');
      if (selected) {
        await invoke('stop_mission_log');
        applyFollow(null);
        replay = selected;
        page = 0;
      }
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }
</script>

<section class="inventory-detail replay" aria-labelledby="mission-replay-title">
  <div class="replay-heading">
    <div><h2 id="mission-replay-title">Rejeu du journal Warframe</h2>
      <p>Débuts, fins et abandons relevés dans le journal. Les temps sont relatifs à la session de jeu.</p></div>
    <div class="replay-actions">
      <button type="button" disabled={busy} onclick={openReplay}>Choisir un journal…</button>
      <button type="button" disabled={busy} onclick={() => changeFollow(false)}>{followed ? 'Changer le journal suivi…' : 'Suivre un journal…'}</button>
      {#if followed}<button type="button" disabled={busy} onclick={() => changeFollow(true)}>Arrêter le suivi du journal</button>{/if}
    </div>
  </div>
  {#if followed}<p>Suivi local · {followed} · Actualisation toutes les quatre secondes dans cet onglet</p>{/if}
  <p class="notice" role="status">{warning}</p>
  {#if busy}<p role="status">Lecture du journal…</p>{/if}
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
  {#if replay}
    <p role="status">{replay.filename} · {replay.rows.length} {replay.rows.length === 1 ? 'segment' : 'segments'}</p>
    {#if replay.rows.length}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (the overflow region must be keyboard-scrollable) -->
      <div class="replay-table" tabindex="0" role="region" aria-label="Segments relevés dans le journal">
        <table>
          <thead><tr><th scope="col">Type</th><th scope="col">Début</th><th scope="col">Fin</th><th scope="col">État</th><th scope="col">Récompenses rapprochées</th></tr></thead>
          <tbody>
            {#each replay.rows.slice(page * pageSize, (page + 1) * pageSize) as row}
              {@const report = matches.get(row)}
              <tr><th scope="row">{row.kind}</th><td>{format.format(row.started)} s</td>
                <td>{row.ended === null ? '—' : `${format.format(row.ended)} s`}</td><td>{outcome[row.outcome]}</td>
                <td>{#if report}
                  <details><summary>{format.format(BigInt(report.credits))} crédits · {format.format(BigInt(report.endo))} endo</summary>
                    {#if report.items.length}<ul>{#each report.items as item (item.key)}<li>{format.format(BigInt(item.quantity))} × {item.name}</li>{/each}</ul>{/if}
                    <p>Relevé associé par type et heure de fin.</p>
                  </details>
                {:else}—{/if}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if replay.rows.length > pageSize}
        <div class="replay-heading"><button type="button" disabled={page === 0} onclick={() => page--}>Précédent</button>
          <span>Page {page + 1} sur {Math.ceil(replay.rows.length / pageSize)}</span>
          <button type="button" disabled={(page + 1) * pageSize >= replay.rows.length} onclick={() => page++}>Suivant</button></div>
      {/if}
    {:else}<p>Aucun début de mission reconnu dans ce fichier.</p>{/if}
  {/if}
</section>

<style>
  .replay { display: block; margin-block: 1rem; }
  .replay-heading { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .75rem; }
  .replay-actions { display: flex; flex-wrap: wrap; gap: .5rem; }
  .replay-table { overflow: auto; max-block-size: 24rem; }
  .replay-table table { width: 100%; border-collapse: collapse; text-align: start; }
  .replay-table th, .replay-table td { padding: .5rem; text-align: start; border-bottom: 1px solid var(--border); }
  .replay-table thead { position: sticky; inset-block-start: 0; background: var(--panel); z-index: 1; }
</style>
