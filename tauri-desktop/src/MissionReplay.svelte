<script>
  import { invoke } from '@tauri-apps/api/core';
  import { onMount } from 'svelte';
  import { missionRewardSource } from './missionRewardSummary.js';
  import { matchMissionRewards } from './missionMatches.js';

  let { rewardReports = [], onRewardSources = null } = $props();

  let replay = $state.raw(null);
  let archived = $state.raw(null);
  let archiveBusy = $state(false);
  let archiveError = $state('');
  let archiveMessage = $state('');
  let archivePage = $state(0);
  const localTime = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'medium' });
  const matches = $derived(matchMissionRewards(replay?.rows ?? [], rewardReports));
  const archivedSegments = $derived((archived ?? []).map(item => ({ ...item, outcome: 'committed' })));
  const archivedMatches = $derived(matchMissionRewards(archivedSegments, rewardReports));
  let busy = $state(false);
  let error = $state('');
  let page = $state(0);
  let followed = $state('');
  let autoArchive = $state(false);
  let followArchiveStatus = $state('');
  let warning = $state('');
  let seen = null;
  let pendingPoll = $state(false);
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
      const report = await invoke('poll_mission_log', { seen, autoArchive });
      if (destroyed || request !== revision) return;
      applyFollow(report);
      if (!autoArchive) return;
      if (report?.archive_error) followArchiveStatus = report.archive_error;
      if (report?.archive_import) {
        const { added, duplicates, undated } = report.archive_import;
        followArchiveStatus = `${added} ajoutées · ${duplicates} déjà présentes · ${undated} fins sans date ignorées`;
        if (archived) await refreshArchive();
      }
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
    if (busy || archiveBusy) return;
    busy = true;
    revision++;
    error = '';
    try {
      if (stop) {
        await invoke('stop_mission_log');
        autoArchive = false;
        applyFollow(null);
      } else {
        const report = await invoke('choose_mission_log');
        if (report && !destroyed) { autoArchive = false; page = 0; applyFollow(report); }
      }
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }

  async function refreshArchive(importLog = false) {
    if (archiveBusy || busy) return;
    archiveBusy = true;
    archiveError = archiveMessage = '';
    try {
      if (importLog) {
        const report = await invoke('archive_mission_log');
        if (!report || destroyed) return;
        archiveMessage = `${report.added} ajoutées · ${report.duplicates} déjà présentes · ${report.undated} fins sans date ignorées`;
      }
      const result = await invoke('observed_missions');
      if (!destroyed) {
        archived = result;
        if (importLog) archivePage = 0;
      }
    } catch (reason) {
      if (!destroyed) archiveError = String(reason);
    } finally { archiveBusy = false; }
  }

  async function openReplay() {
    if (busy || archiveBusy) return;
    busy = true;
    revision++;
    error = '';
    try {
      const selected = await invoke('replay_mission_log');
      if (selected) {
        await invoke('stop_mission_log');
        autoArchive = false;
        applyFollow(null);
        replay = selected;
        page = 0;
      }
    } catch (reason) { error = String(reason); }
    finally { busy = false; }
  }
</script>

{#snippet rewardDetails(report)}
  {#if report}
    <details><summary>{format.format(BigInt(report.credits))} crédits · {format.format(BigInt(report.endo))} endo</summary>
      {#if report.items.length}<ul>{#each report.items as item (item.key)}
        {@const destination = onRewardSources && missionRewardSource(item)}
        <li>{format.format(BigInt(item.quantity))} × {item.name}
          {#if destination}<button type="button" aria-label={`Voir les sources de ${item.name}`}
            onclick={() => onRewardSources(destination)}>Voir les sources</button>{/if}
        </li>
      {/each}</ul>{/if}
      <p>Relevé associé par type et heure de fin.</p>
    </details>
  {:else}—{/if}
{/snippet}

<section class="inventory-detail replay" aria-labelledby="mission-replay-title">
  <div class="replay-heading">
    <div><h2 id="mission-replay-title">Rejeu du journal Warframe</h2>
      <p>Débuts, fins et abandons relevés dans le journal. Les temps sont relatifs à la session de jeu.</p></div>
    <div class="replay-actions">
      <button type="button" disabled={busy || archiveBusy} onclick={openReplay}>Choisir un journal…</button>
      <button type="button" disabled={busy || archiveBusy} onclick={() => changeFollow(false)}>{followed ? 'Changer le journal suivi…' : 'Suivre un journal…'}</button>
      {#if followed}<button type="button" disabled={busy || archiveBusy} onclick={() => changeFollow(true)}>Arrêter le suivi du journal</button>{/if}
    </div>
  </div>
  {#if followed}
    <p>Suivi local · {followed} · Actualisation toutes les quatre secondes dans cet onglet</p>
    <label><input type="checkbox" bind:checked={autoArchive} disabled={busy || pendingPoll}
      onchange={() => { followArchiveStatus = ''; }}> Archiver les fins datées du journal suivi</label>
    {#if autoArchive}<p role="status">{followArchiveStatus}</p>{/if}
  {/if}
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
                <td>{@render rewardDetails(report)}</td>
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

<details class="inventory-detail replay">
  <summary id="mission-archive-title">Historique local des fins de mission</summary>
  <div class="replay-heading">
    <p>Enregistre les fins datées d’un journal choisi. Les récompenses s’affichent lorsqu’un relevé importé correspond à une seule mission.</p>
    <div class="replay-actions">
      <button type="button" disabled={busy || archiveBusy} onclick={() => refreshArchive(false)}>Afficher l’historique local</button>
      <button type="button" disabled={busy || archiveBusy} onclick={() => refreshArchive(true)}>Importer les fins datées…</button>
    </div>
  </div>
  <p role="status">{archiveBusy ? 'Traitement de l’historique…' : archiveMessage}</p>
  {#if archiveError}<p class="notice" role="alert">{archiveError}</p>{/if}
  {#if archived?.length}
    <p>{format.format(archived.length)} {archived.length === 1 ? 'fin de mission enregistrée' : 'fins de mission enregistrées'}</p>
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (the overflow region must be keyboard-scrollable) -->
    <div class="replay-table" tabindex="0" role="region" aria-labelledby="mission-archive-title">
      <table>
        <thead><tr><th scope="col">Type</th><th scope="col">Fin (heure locale)</th><th scope="col">Durée</th><th scope="col">Récompenses rapprochées</th></tr></thead>
        <tbody>
          {#each archivedSegments.slice(archivePage * pageSize, (archivePage + 1) * pageSize) as item}
            <tr>
              <th scope="row">{item.kind}</th>
              <td><time datetime={new Date(item.ended_at).toISOString()}>{localTime.format(item.ended_at)}</time></td>
              <td>{format.format((item.ended_at - item.started_at) / 1000)} s</td>
              <td>{@render rewardDetails(archivedMatches.get(item))}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if archived.length > pageSize}
      <div class="replay-heading">
        <button type="button" disabled={archivePage === 0} onclick={() => archivePage--}>Précédent</button>
        <span>Page {archivePage + 1} sur {Math.ceil(archived.length / pageSize)}</span>
        <button type="button" disabled={(archivePage + 1) * pageSize >= archived.length} onclick={() => archivePage++}>Suivant</button>
      </div>
    {/if}
  {:else if archived}
    <p>Aucune fin datée enregistrée.</p>
  {/if}
</details>

<style>
  .replay { display: block; margin-block: 1rem; }
  .replay-heading { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .75rem; }
  .replay-actions { display: flex; flex-wrap: wrap; gap: .5rem; }
  .replay-table { overflow: auto; max-block-size: 24rem; }
  .replay-table table { width: 100%; border-collapse: collapse; text-align: start; }
  .replay-table th, .replay-table td { padding: .5rem; text-align: start; border-bottom: 1px solid var(--border); }
  .replay-table thead { position: sticky; inset-block-start: 0; background: var(--panel); z-index: 1; }
</style>
