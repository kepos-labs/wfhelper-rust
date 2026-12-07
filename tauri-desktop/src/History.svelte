<script>
  import { onMount, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { dayInRange, dayKey, historyRange } from './historyDates.js';
  import { localSession } from './historySession.js';
  import { compareTradeYears, groupTradeFlows, recentTradeDays, summarizeTrades, tradePeriod } from './tradeSummary.js';
  import HistoryChart from './HistoryChart.svelte';
  import PersonalLoadouts from './PersonalLoadouts.svelte';
  import { averagePrice, fifoCostBasis, summarizeTradeItems } from './tradeItems.js';

  let { mode, data = $bindable(null), localTrades = $bindable(null), tradeSource = $bindable('ledger') } = $props();
  const trading = $derived(mode === 'trades');
  let profile = $state(false);
  const count = new Intl.NumberFormat('fr-FR');
  const signed = new Intl.NumberFormat('fr-FR', { signDisplay: 'exceptZero' });
  const display = (amount, formatter = count) => amount == null ? '—' : formatter.format(BigInt(amount));
  const time = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'short', timeStyle: 'short' });
  const tradeDay = new Intl.DateTimeFormat('fr-FR', { dateStyle: 'medium', timeZone: 'UTC' });
  const tradeMonth = new Intl.DateTimeFormat('fr-FR', { month: 'long', year: 'numeric', timeZone: 'UTC' });
  const presets = [
    ['all', 'Tout'], [30, '30 jours'], [90, '90 jours'], [365, '365 jours'],
    ['ytd', 'Depuis janvier'], ['lastYear', 'Année précédente'],
  ];
  const pageSize = 40;
  let busy = $state(false);
  let exporting = $state(false);
  let exportStatus = $state('');
  let exportError = $state('');
  let error = $state('');
  let start = $state('');
  let end = $state('');
  let preset = $state('all');
  const reversed = $derived(Boolean(start && end && start > end));
  let partnerQuery = $state('');
  let query = $state('');
  let type = $state('');
  let resource = $state('');
  let metric = $state('delta');
  let page = $state(0);
  let granularity = $state('day');
  let flowPage = $state(0);
  let flowSelection = $state('');
  let itemPage = $state(0);
  let status = $state(null);
  let localStats = $state.raw(null);
  let localClock = $state.raw(new Date());
  let showArchive = $state(Boolean(data));
  let localPending = false;
  let localWarning = $state('');
  const localTradeHelp = 'Échanges de provenance « live » enregistrés dans le registre local. Les imports RGPD n’alimentent pas ce compteur.';
  let ledgerBusy = $state(false);
  let ledgerError = $state('');
  let ledgerMessage = $state('');
  let pendingImport = $state.raw(null);
  let ledgerFileInput = $state(null);
  let ledgerPreviewHeading = $state(null);
  let editRow = $state.raw(null);
  let editForm = $state(null);
  let editButton = null;
  const tradeKinds = { Vente: 'sale', Achat: 'purchase', Échange: 'trade' };
  const usingLedger = $derived(trading && tradeSource === 'ledger');
  const activeData = $derived(trading ? (usingLedger ? localTrades : data) : showArchive ? data : localStats?.snapshot);
  const session = $derived(!trading && !showArchive
    ? localSession(localStats?.snapshot, localClock) : null);
  let followedFile = $state('');
  let followWarning = $state('');
  let followBusy = $state(false);
  let pollPending = false;
  let followGeneration = 0;
  let seenRevision = null;
  let unmounted = false;
  const resources = $derived(trading ? [] :
    [...new Map((activeData?.rows ?? []).flatMap(row => row.resources.map(entry => [entry.id, entry.label])))]);
  const filtered = $derived.by(() => {
    if (reversed) return [];
    const term = query.trim().toLocaleLowerCase();
    const partnerTerm = usingLedger ? partnerQuery.trim().toLocaleLowerCase() : '';
    return (activeData?.rows ?? []).filter(row => {
      const day = trading ? dayKey(new Date(row.date)) : row.date;
      return dayInRange(day, start, end) && (trading
        ? (!type || row.kind === type)
          && (!partnerTerm || row.partner?.toLocaleLowerCase().includes(partnerTerm))
          && (!term || row.items.some(item => [item.name, item.internalName, item.marketSlug]
            .some(value => value?.toLocaleLowerCase().includes(term))))
        : !resource || row.resources.some(entry => entry.id === resource));
    });
  });
  const flows = $derived(trading ? groupTradeFlows(filtered, granularity) : []);
  const selectedFlow = $derived(flows.find(flow => flow.period === flowSelection));
  const rows = $derived(selectedFlow ? filtered.filter(row => tradePeriod(row.date, granularity) === selectedFlow.period) : filtered);
  const activeDays = $derived(trading ? new Set(rows.map(row => tradePeriod(row.date))).size : 0);
  const flowPages = $derived(Math.max(1, Math.ceil(flows.length / pageSize)));
  const activeFlowPage = $derived(Math.min(flowPage, flowPages - 1));
  const visibleFlows = $derived(flows.slice(activeFlowPage * pageSize, (activeFlowPage + 1) * pageSize));
  const pages = $derived(Math.max(1, Math.ceil(rows.length / pageSize)));
  const activePage = $derived(Math.min(page, pages - 1));
  const visible = $derived(rows.slice(activePage * pageSize, (activePage + 1) * pageSize));
  const tradeTotals = $derived(trading ? summarizeTrades(rows) : null);
  const recentDays = $derived(trading && activeData ? recentTradeDays(activeData.rows, localClock) : []);
  const todayTrades = $derived(recentDays.at(-1));
  const yearComparison = $derived(trading && activeData?.rows.length ? compareTradeYears(activeData.rows) : null);
  const tradeItems = $derived(trading ? summarizeTradeItems(rows) : null);
  let showCostBasis = $state(false);
  const costBasis = $derived(showCostBasis && trading && activeData ? fifoCostBasis(activeData.rows) : null);
  function displayTradeCents(value) {
    if (value === null) return 'Inconnue';
    const magnitude = value < 0n ? -value : value;
    return (value < 0n ? '−' : '') + count.format(magnitude / 100n)
      + ',' + (magnitude % 100n).toString().padStart(2, '0') + ' p';
  }
  const matchingItems = $derived.by(() => {
    const term = query.trim().toLocaleLowerCase();
    return tradeItems?.items.filter(item => !term || [...item.aliases].some(value => value.includes(term))) ?? [];
  });
  const itemPages = $derived(Math.max(1, Math.ceil(matchingItems.length / pageSize)));
  const activeItemPage = $derived(Math.min(itemPage, itemPages - 1));
  const visibleItems = $derived(matchingItems.slice(activeItemPage * pageSize, (activeItemPage + 1) * pageSize));
  const chartResource = $derived(!trading ? resources.find(([id]) => id === resource) : null);
  const activityRows = $derived(trading ? [] : (activeData?.rows ?? []).filter(row => dayInRange(row.date, start, end)));
  const activityCounters = [['relics', 'Reliques ouvertes'], ['trades', 'Échanges'], ['days', 'Jours joués']];

  function flowLabel(period, grouping = granularity) {
    return grouping === 'month' ? tradeMonth.format(new Date(period + '-01T00:00:00Z'))
      : tradeDay.format(new Date(period + 'T00:00:00Z'));
  }

  function resetFlow() {
    flowSelection = '';
    flowPage = 0;
    itemPage = 0;
  }

  function selectFlow(period) {
    flowSelection = period;
    page = itemPage = 0;
    requestAnimationFrame(() => status?.focus());
  }

  function displayAverage(amount, units) {
    const value = averagePrice(amount, units);
    return value ? `${display(value[0])},${value[1]}` : '—';
  }

  function displayVariation(value) {
    if (value === null) return '—';
    const sign = value < 0n ? '−' : value > 0n ? '+' : '';
    const absolute = value < 0n ? -value : value;
    return `${sign}${display(absolute / 10n)},${absolute % 10n} %`;
  }

  function applyPreset(value) {
    const range = historyRange(value, new Date(), !trading && activeData?.basis === 'Jours UTC');
    start = range.from;
    end = range.to;
    preset = value;
    page = 0;
    resetFlow();
  }

  function chooseStatsMode(archive) {
    if (showArchive === archive) return;
    showArchive = archive;
    resource = '';
    applyPreset('all');
  }

  async function pollLocalStats() {
    localClock = new Date();
    if (localPending) return;
    localPending = true;
    try {
      const next = await invoke('local_inventory_stats', { seen: localStats?.revision ?? null });
      if (!unmounted) {
        localStats = { ...next, snapshot: next.snapshot ?? localStats?.snapshot };
        localWarning = next.warning ?? '';
      }
    } catch (reason) {
      if (!unmounted) localWarning = String(reason);
    } finally { localPending = false; }
  }

  function applyStatsSource(result) {
    followedFile = result?.filename ?? '';
    followWarning = result?.warning ? 'Dernier historique valide conservé · ' + result.warning : '';
    seenRevision = result?.revision ?? null;
    if (result?.snapshot) {
      const basisChanged = data && data.basis !== result.snapshot.basis;
      data = result.snapshot;
      if (basisChanged && showArchive && preset !== 'custom') applyPreset(preset);
    }
  }

  async function pollStats() {
    if (trading || busy || followBusy || pollPending) return;
    pollPending = true;
    const generation = followGeneration;
    try {
      const result = await invoke('poll_stats_source', { seen: seenRevision });
      if (!unmounted && !trading && generation === followGeneration) applyStatsSource(result);
    } catch (reason) {
      if (!unmounted && !trading && generation === followGeneration) followWarning = String(reason);
    } finally { pollPending = false; }
  }

  async function changeStatsFollow(stop) {
    if (busy || followBusy) return;
    followBusy = true;
    followGeneration++;
    error = '';
    try {
      if (stop) {
        await invoke('stop_stats_source');
        if (!unmounted) applyStatsSource(null);
      } else {
        const result = await invoke('choose_stats_source');
        if (result && !unmounted) {
          applyStatsSource(result);
          chooseStatsMode(true);
          applyPreset('all');
          resource = '';
        }
      }
    } catch (reason) {
      if (!unmounted) error = String(reason);
    } finally { followBusy = false; }
  }

  onMount(() => {
    if (trading) {
      void loadLedger();
      const clock = setInterval(() => { localClock = new Date(); }, 60_000);
      return () => { unmounted = true; clearInterval(clock); };
    }
    void pollStats();
    void pollLocalStats();
    const timer = setInterval(() => {
      void pollStats();
      void pollLocalStats();
    }, 4000);
    return () => {
      unmounted = true;
      clearInterval(timer);
    };
  });

  async function importFile(event) {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = '';
    if (!file || busy || followBusy) return;
    error = '';
    if (file.size > 32 * 1024 * 1024) {
      error = 'Le fichier dépasse 32 Mio.';
      return;
    }
    busy = true;
    const requestedTrades = trading;
    if (!requestedTrades) followGeneration++;
    try {
      const result = await invoke(requestedTrades ? 'import_trades' : 'import_stats', { content: await file.text() });
      if (!requestedTrades) {
        await invoke('stop_stats_source');
        applyStatsSource(null);
      }
      data = result;
      if (requestedTrades) tradeSource = 'archive';
      if (!requestedTrades) chooseStatsMode(true);
      applyPreset('all');
      query = type = resource = '';
      page = 0;
    } catch (reason) {
      error = String(reason);
    } finally { busy = false; }
  }

  function chooseTradeSource(source) {
    if (tradeSource === source) return;
    tradeSource = source;
    pendingImport = null;
    editRow = null;
    applyPreset('all');
    query = partnerQuery = type = error = exportError = exportStatus = '';
    if (source === 'ledger' && !localTrades) void loadLedger();
  }

  async function loadLedger() {
    if (ledgerBusy) return;
    ledgerBusy = true;
    ledgerError = '';
    try {
      const result = await invoke('trade_ledger_snapshot');
      if (!unmounted) localTrades = result;
    } catch (reason) {
      if (!unmounted) ledgerError = String(reason);
    } finally { ledgerBusy = false; }
  }

  async function previewLedger(event) {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = '';
    if (!file || ledgerBusy || editRow || exporting) return;
    ledgerError = ledgerMessage = '';
    pendingImport = null;
    if (file.size > 32 * 1024 * 1024) {
      ledgerError = 'Le fichier dépasse 32 Mio.';
      return;
    }
    ledgerBusy = true;
    try {
      const content = await file.text();
      const report = await invoke('trade_ledger_preview', { content });
      if (unmounted) return;
      pendingImport = { name: file.name, content, report };
      await tick();
      ledgerPreviewHeading?.focus();
    } catch (reason) {
      if (!unmounted) ledgerError = String(reason);
    } finally { ledgerBusy = false; }
  }

  async function cancelLedgerPreview() {
    pendingImport = null;
    ledgerError = '';
    await tick();
    ledgerFileInput?.focus();
  }

  async function confirmLedgerImport(event) {
    event.preventDefault();
    if (!pendingImport?.report.added || ledgerBusy) return;
    ledgerBusy = true;
    ledgerError = ledgerMessage = '';
    try {
      // Reuse the reviewed content even if the original file changed on disk.
      // The backend checks the current ledger again under the write lock.
      const { report, snapshot } = await invoke('trade_ledger_import', { content: pendingImport.content });
      if (unmounted) return;
      localTrades = snapshot;
      pendingImport = null;
      ledgerMessage = `${report.added} ajoutés · ${report.duplicates} doublons · ${report.conflicts} conflits ignorés · ${report.rejected} échanges écartés · ${report.rejected_items} objets écartés`;
      page = 0;
      resetFlow();
      ledgerBusy = false;
      await tick();
      ledgerFileInput?.focus();
    } catch (reason) {
      if (!unmounted) ledgerError = String(reason);
    } finally { ledgerBusy = false; }
  }

  async function beginTradeEdit(row, event) {
    if (ledgerBusy || pendingImport || exporting) return;
    editButton = event.currentTarget;
    editRow = row;
    ledgerError = ledgerMessage = '';
    await tick();
    editForm?.elements.type.focus();
  }

  async function finishTradeEdit() {
    editRow = null;
    await tick();
    (editButton?.isConnected ? editButton : status)?.focus();
    editButton = null;
  }

  async function saveTrade(event) {
    event.preventDefault();
    if (!editRow || ledgerBusy) return;
    const input = new FormData(event.currentTarget);
    const patch = {};
    for (const [field, previous] of [
      ['type', tradeKinds[editRow.kind]], ['platChange', editRow.platinum],
      ['credits', editRow.credits], ['tradeTax', editRow.tax],
    ]) {
      const value = input.get(field);
      const next = field === 'type' ? value : value === '' ? null : Number(value);
      if (next !== (field === 'type' || previous == null ? previous : Number(previous))) patch[field] = next;
    }
    const partner = String(input.get('partner') ?? '').trim();
    if (partner !== (editRow.partner ?? '')) patch.partner = partner || null;
    if (!Object.keys(patch).length) {
      await finishTradeEdit();
      return;
    }
    ledgerBusy = true;
    ledgerError = ledgerMessage = '';
    try {
      const result = await invoke('trade_ledger_update', { id: editRow.id, patch });
      if (unmounted) return;
      localTrades = result;
      ledgerMessage = 'Correction enregistrée.';
      ledgerBusy = false;
      await finishTradeEdit();
    } catch (reason) {
      if (!unmounted) ledgerError = String(reason);
    } finally { ledgerBusy = false; }
  }

  async function exportRows(format) {
    if (busy || ledgerBusy || editRow || exporting || reversed || !rows.length) return;
    exporting = true;
    exportStatus = '';
    exportError = '';
    try {
      const file = usingLedger && format === 'trades-json'
        ? await invoke('trade_ledger_export', { ids: rows.map(row => row.id) })
        : await invoke('export_history', { format, rows, basis: activeData?.basis ?? '' });
      if (file) exportStatus = `Résultats exportés · ${file}`;
    } catch (reason) {
      exportError = String(reason);
    } finally { exporting = false; }
  }
</script>

<header>
  <div><h1>{trading ? 'Analyse des échanges' : 'Statistiques'}</h1>
    <p>{trading ? 'Journal des transactions' : profile ? 'Profil local' : activeData?.basis ?? 'Historique des ressources'}</p>
  </div>
  {#if activeData && (trading || !profile)}
    <div class="history-export">
      {#if trading}<button disabled={busy || ledgerBusy || Boolean(editRow) || exporting || !rows.length} onclick={() => exportRows('trades-csv')}>Exporter CSV…</button>{/if}
      <button disabled={busy || ledgerBusy || Boolean(editRow) || exporting || !rows.length} onclick={() => exportRows(trading ? 'trades-json' : 'stats-json')}>{usingLedger ? 'Exporter JSON sans partenaire…' : 'Exporter JSON…'}</button>
    </div>
  {/if}
</header>

{#if !trading}
  <div class="eras" aria-label="Vues des statistiques">
    <button type="button" aria-pressed={!profile} onclick={() => { profile = false; }}>Historique</button>
    <button type="button" aria-pressed={profile} onclick={() => { profile = true; }}>Profil</button>
  </div>
{/if}
{#if !trading && profile}
  <PersonalLoadouts />
{:else}

{#if trading}
  <fieldset class="stats-mode">
    <legend>Source des échanges</legend>
    <label><input type="radio" name="trade-source" checked={usingLedger} onchange={() => chooseTradeSource('ledger')} disabled={busy || ledgerBusy || Boolean(editRow) || exporting} /> Registre local</label>
    <label><input type="radio" name="trade-source" checked={!usingLedger} onchange={() => chooseTradeSource('archive')} disabled={busy || ledgerBusy || Boolean(editRow) || exporting} /> Archive en lecture seule</label>
  </fieldset>
{/if}
{#if usingLedger}
  <label class="history-import">Prévisualiser un export JSON d’échanges WFHelper
    <input type="file" accept=".json,application/json" onchange={previewLedger} bind:this={ledgerFileInput}
      aria-describedby="ledger-format" disabled={ledgerBusy || Boolean(editRow) || exporting} />
  </label>
  <p id="ledger-format">Les échanges RGPD déjà normalisés par WFHelper sont acceptés. Le format brut fourni par Digital Extremes reste à vérifier.</p>
  {#if pendingImport}
    {@const report = pendingImport.report}
    <form class="ledger-edit" aria-labelledby="ledger-preview-title" onsubmit={confirmLedgerImport}>
      <h2 id="ledger-preview-title" tabindex="-1" bind:this={ledgerPreviewHeading}>Aperçu de l’import</h2>
      <p>{pendingImport.name}</p>
      <p>{report.added} à ajouter · {report.duplicates} doublons · {report.conflicts} conflits à ignorer · {report.rejected} échanges écartés · {report.rejected_items} objets écartés</p>
      <div class="trade-flow-controls">
        {#if report.added}<button type="submit" disabled={ledgerBusy}>Confirmer l’ajout au registre</button>{/if}
        <button type="button" disabled={ledgerBusy} onclick={cancelLedgerPreview}>Annuler l’aperçu</button>
      </div>
    </form>
  {/if}
  {#if !localTrades && ledgerError}
    <button type="button" disabled={ledgerBusy} onclick={loadLedger}>Réessayer la lecture</button>
  {:else if localTrades && !localTrades.rows.length}
    <p>Le registre est vide. Ajoute un export d’échanges WFHelper pour commencer.</p>
  {/if}
  {#if editRow}
    <form class="ledger-edit" aria-labelledby="ledger-edit-title" onsubmit={saveTrade} bind:this={editForm}>
      <h2 id="ledger-edit-title">Corriger l’échange du {time.format(new Date(editRow.date))}</h2>
      <p id="ledger-optional">Laisse les crédits ou la taxe vides si le montant est inconnu.</p>
      <fieldset disabled={ledgerBusy}>
        <legend>Détails de l’échange</legend>
        <div class="history-boundaries">
          <div>
            <label for="ledger-partner">Partenaire</label>
            <input id="ledger-partner" name="partner" value={editRow.partner ?? ''} maxlength="120"
              spellcheck="false" autocapitalize="none" autocomplete="off" aria-describedby="ledger-partner-help" />
            <small id="ledger-partner-help">Vide pour effacer le partenaire enregistré.</small>
          </div>
          <div>
            <label for="ledger-type">Type</label>
            <select id="ledger-type" name="type" value={tradeKinds[editRow.kind]}>
              {#each Object.entries(tradeKinds) as [label, value] (value)}<option {value}>{label}</option>{/each}
            </select>
          </div>
          <div>
            <label for="ledger-platinum">Platine (obligatoire)</label>
            <input id="ledger-platinum" name="platChange" type="number" min="0" max="10000000" step="1" value={editRow.platinum} required />
          </div>
          <div>
            <label for="ledger-credits">Crédits</label>
            <input id="ledger-credits" name="credits" type="number" min="0" max="10000000000" step="1" value={editRow.credits ?? ''} aria-describedby="ledger-optional" />
          </div>
          <div>
            <label for="ledger-tax">Taxe</label>
            <input id="ledger-tax" name="tradeTax" type="number" min="0" max="10000000000" step="1" value={editRow.tax ?? ''} aria-describedby="ledger-optional" />
          </div>
        </div>
      </fieldset>
      <div class="trade-flow-controls">
        <button type="submit" disabled={ledgerBusy}>Enregistrer la correction</button>
        <button type="button" disabled={ledgerBusy} onclick={finishTradeEdit}>Annuler</button>
      </div>
    </form>
  {/if}
  <p role="status">{ledgerBusy ? 'Traitement du registre…' : ledgerMessage}</p>
  {#if ledgerError}<p class="notice" role="alert">{ledgerError}</p>{/if}
{:else}
  <label class="history-import">{trading ? 'Ouvrir une archive JSON en lecture seule' : 'Importer un historique JSON'}
    <input type="file" accept=".json,application/json" onchange={importFile} disabled={busy || followBusy || exporting} />
  </label>
{/if}
{#if !trading}
  <section class="inventory-detail stats-follow" aria-labelledby="stats-follow-title">
    <div>
      <h2 id="stats-follow-title">Suivi des statistiques</h2>
      <p>Les soldes et variations sont enregistrés sur cet appareil à partir des instantanés d’inventaire acceptés.</p>
      <fieldset class="stats-mode">
        <legend>Historique affiché</legend>
        <label><input type="radio" name="stats-mode" checked={!showArchive} onchange={() => chooseStatsMode(false)} /> Relevés locaux</label>
        <label><input type="radio" name="stats-mode" checked={showArchive} onchange={() => chooseStatsMode(true)} /> Archives importées</label>
      </fieldset>
      {#if !showArchive}
        <p role="status">{localWarning || (localStats?.recording === false
          ? 'Connecte une source d’inventaire pour enregistrer de nouveaux relevés.'
          : localStats && !localStats.snapshot.rows.length ? 'En attente d’un instantané d’inventaire récent.' : '')}</p>
      {/if}
      <p>{followedFile ? `Source suivie · ${followedFile}` : 'Choisis le fichier stats-history.json de WFHelper.'}</p>
      <p class="notice" role="status">{followWarning}</p>
    </div>
    <div class="history-export">
      <button type="button" disabled={busy || followBusy} onclick={() => changeStatsFollow(false)}>
        {followedFile ? 'Changer de fichier…' : 'Suivre un fichier…'}
      </button>
      {#if followedFile}<button type="button" disabled={busy || followBusy} onclick={() => changeStatsFollow(true)}>Arrêter le suivi</button>{/if}
    </div>
  </section>
{/if}
{#if busy}<p role="status">Lecture de l’historique…</p>{/if}
{#if error}<p class="notice" role="alert">{data ? 'Historique précédent conservé · ' : ''}{error}</p>{/if}
<p role="status">{exportStatus}</p>
{#if exportError}<p class="notice" role="alert">{exportError}</p>{/if}

{#if !trading && !showArchive && localStats}
  <details class="session-summary" open>
    <summary>Résumé du jour · relevés locaux</summary>
    {#if session}
      {#if session.resources.length}
        <p>Variations entre les relevés d’inventaire acceptés. Les soldes correspondent au dernier relevé connu de chaque ressource.</p>
        {#if localStats.recording === false || localWarning}<p>Derniers relevés valides conservés.</p>{/if}
        <div class="inventory-table">
          <table>
            <thead><tr><th scope="col">Ressource</th><th scope="col">Variation</th><th scope="col">Dernier solde connu</th></tr></thead>
            <tbody>
              {#each session.resources as entry (entry.id)}
                <tr><th scope="row">{entry.label}</th><td>{display(entry.delta, signed)}</td><td>{display(entry.balance)}</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
      {/if}
      {#if session.relics != null}<p>Reliques ouvertes (estimation) · {display(session.relics)}</p>{/if}
      {#if session.trades != null}<p>Échanges du registre · {display(session.trades)}</p>{/if}
    {:else}
      <p>Aucun relevé local aujourd’hui.</p>
    {/if}
    <p>{localTradeHelp}</p>
    {#if localStats.tradeWarning}<p role="status">{localStats.tradeWarning}</p>{/if}
  </details>
{/if}

{#if todayTrades}
  <section class="inventory-detail recent-trades" aria-labelledby="recent-trades-title">
    <h2 id="recent-trades-title">Échanges des dix derniers jours</h2>
    <p>{usingLedger ? 'Registre local' : 'Archive en lecture seule'} · Tous les échanges de cette source sur la période.</p>
    <dl class="trade-totals" aria-label="Échanges d’aujourd’hui">
      <div><dt>Ventes aujourd’hui</dt><dd>{count.format(todayTrades.sales)}</dd></div>
      <div><dt>Achats aujourd’hui</dt><dd>{count.format(todayTrades.purchases)}</dd></div>
      <div><dt>Trocs aujourd’hui</dt><dd>{count.format(todayTrades.swaps)}</dd></div>
      <div><dt>Solde de platine aujourd’hui</dt><dd>{display(todayTrades.balance, signed)}</dd></div>
    </dl>
    <details class="trade-flow">
      <summary id="recent-trades-detail">Détail jour par jour</summary>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
      <div class="inventory-table trade-years-table" role="region" aria-labelledby="recent-trades-detail" tabindex="0">
        <table>
          <thead><tr><th scope="col">Jour</th><th scope="col">Platine reçu</th><th scope="col">Platine dépensé</th>
            <th scope="col">Solde</th><th scope="col">Transactions</th></tr></thead>
          <tbody>
            {#each recentDays as day (day.period)}
              <tr>
                <th scope="row"><time datetime={day.period}>{flowLabel(day.period, 'day')}</time></th>
                {#if day.transactions}
                  <td>{display(day.received)}</td><td>{display(day.spent)}</td>
                  <td>{display(day.balance, signed)}</td><td>{count.format(day.transactions)}</td>
                {:else}
                  <td colspan="4">Aucune transaction dans cette source</td>
                {/if}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </details>
  </section>
{/if}

{#if activeData}
  <fieldset class="history-dates">
    <legend>Période</legend>
    <div class="history-presets">
      {#each presets as [value, label] (value)}
        <button type="button" aria-pressed={preset === value} onclick={() => applyPreset(value)}>{label}</button>
      {/each}
    </div>
    <div class="history-boundaries">
      <div>
        <label for="history-start">Du</label>
        <input id="history-start" type="date" bind:value={start} oninput={() => { preset = 'custom'; page = 0; resetFlow(); }}
          aria-invalid={reversed} aria-describedby={reversed ? 'history-date-error' : undefined} />
      </div>
      <div>
        <label for="history-end">Au</label>
        <input id="history-end" type="date" bind:value={end} oninput={() => { preset = 'custom'; page = 0; resetFlow(); }}
          aria-invalid={reversed} aria-describedby={reversed ? 'history-date-error' : undefined} />
      </div>
    </div>
    {#if reversed}<p class="notice" id="history-date-error" role="alert">La date de fin doit être égale ou postérieure à la date de début.</p>{/if}
  </fieldset>
  <div class="filters" oninput={() => { page = 0; }} onchange={() => { page = 0; }}>
    {#if trading}
      <label>Type<select bind:value={type} onchange={resetFlow}><option value="">Tous</option>
        {#each ['Vente', 'Achat', 'Échange'] as value (value)}<option {value}>{value}</option>{/each}
      </select></label>
      <label>Objet<input type="search" bind:value={query} oninput={resetFlow} /></label>
      {#if usingLedger}<label>Partenaire<input type="search" bind:value={partnerQuery} oninput={resetFlow} spellcheck="false" /></label>{/if}
    {:else}
      <label>Ressource<select bind:value={resource}><option value="">Toutes</option>
        {#each resources as [id, label] (id)}<option value={id}>{label}</option>{/each}
      </select></label>
      <label>Mesure<select bind:value={metric}><option value="delta">Variation</option><option value="balance">Solde</option></select></label>
    {/if}
  </div>
  {#if selectedFlow}
    <p class="trade-flow-controls">Période sélectionnée · {flowLabel(selectedFlow.period)}
      <button type="button" onclick={() => selectFlow('')}>Retirer le filtre</button>
    </p>
  {/if}
  {#if !reversed}<p id="history-results" role="status" tabindex="-1" bind:this={status}>{count.format(rows.length)} / {count.format(activeData.rows.length)} {trading ? 'transactions' : 'relevés'}</p>{/if}
  {#if tradeTotals && !reversed}
    <dl class="trade-totals" aria-label="Bilan des transactions filtrées">
      <div><dt>Platine reçu</dt><dd>{display(tradeTotals.received)}</dd></div>
      <div><dt>Platine dépensé</dt><dd>{display(tradeTotals.spent)}</dd></div>
      <div><dt>Solde</dt><dd>{display(tradeTotals.balance, signed)}</dd></div>
      <div><dt>Volume</dt><dd>{display(tradeTotals.volume)}</dd></div>
      <div><dt>Ventes</dt><dd>{display(tradeTotals.sales)}</dd></div>
      <div><dt>Achats</dt><dd>{display(tradeTotals.purchases)}</dd></div>
      <div><dt>Échanges</dt><dd>{display(tradeTotals.swaps)}</dd></div>
      <div><dt>Jours actifs</dt><dd>{count.format(activeDays)}</dd></div>
    </dl>
  {/if}
  {#if trading && activeData?.rows.length}
    <details class="trade-flow" bind:open={showCostBasis}>
      <summary>Coût de revient des ventes</summary>
      <p>Les ventes sont rapprochées des achats les plus anciens dans tout le journal importé. Le résultat couvre les unités pour lesquelles un coût a pu être établi.</p>
      {#if costBasis}
        <dl class="trade-totals" aria-label="Coût de revient estimé">
          <div><dt>Unités rapprochées</dt><dd>{count.format(costBasis.matched)}</dd></div>
          <div><dt>Unités sans marge calculable</dt><dd>{count.format(costBasis.unknown)}</dd></div>
          <div><dt>Coût des unités rapprochées</dt><dd>{displayTradeCents(costBasis.matched ? costBasis.cost : null)}</dd></div>
          <div><dt>Marge estimée</dt><dd>{displayTradeCents(costBasis.margin)}</dd></div>
        </dl>
      {/if}
    </details>
  {/if}
  {#if yearComparison}
    {@const { current, previous, balanceChange, volumeChange } = yearComparison}
    <details class="trade-flow">
      <summary id="trade-years-summary">Comparatif annuel</summary>
      <p>Transactions importées du 1er janvier au même jour de chaque année, indépendamment des filtres du journal.</p>
      {#if !current.transactions || !previous.transactions}
        <p>Aucune transaction importée pour
          {#if !current.transactions && !previous.transactions}les deux périodes.
          {:else}{(!current.transactions ? current : previous).to.slice(0, 4)} sur cette période.{/if}
        </p>
      {/if}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
      <div class="inventory-table trade-years-table" role="region" aria-labelledby="trade-years-summary" tabindex="0">
        <table>
          <thead><tr>
            <th scope="col">Mesure</th>
            <th scope="col">Au {tradeDay.format(new Date(current.to + 'T00:00:00Z'))}</th>
            <th scope="col">Au {tradeDay.format(new Date(previous.to + 'T00:00:00Z'))}</th>
            <th scope="col">Écart</th>
          </tr></thead>
          <tbody>
            {#each [
              ['received', 'Platine reçu', null], ['spent', 'Platine dépensé', null],
              ['balance', 'Solde', balanceChange], ['volume', 'Volume', volumeChange],
              ['transactions', 'Transactions', null],
            ] as [key, label, variation] (key)}
              {@const formatter = key === 'balance' ? signed : count}
              <tr>
                <th scope="row">{label}</th>
                <td>{current.transactions ? display(current[key], formatter) : '—'}</td>
                <td>{previous.transactions ? display(previous[key], formatter) : '—'}</td>
                <td>{displayVariation(variation)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </details>
  {/if}
  {#if trading && visibleFlows.length}
    <details class="trade-flow">
      <summary>Flux de platine par période</summary>
      <div class="trade-flow-controls" role="group" aria-label="Regrouper les flux">
        <button type="button" aria-pressed={granularity === 'day'} onclick={() => { granularity = 'day'; resetFlow(); page = 0; }}>Par jour</button>
        <button type="button" aria-pressed={granularity === 'month'} onclick={() => { granularity = 'month'; resetFlow(); page = 0; }}>Par mois</button>
      </div>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
      <div class="inventory-table trade-flow-table" role="region" aria-label="Flux de platine par période" tabindex="0">
        <table>
          <thead><tr><th scope="col">Période</th><th scope="col">Reçu</th><th scope="col">Dépensé</th><th scope="col">Solde</th><th scope="col">Transactions</th></tr></thead>
          <tbody>{#each visibleFlows as flow (flow.period)}
            <tr>
              <th scope="row"><button type="button" aria-pressed={selectedFlow?.period === flow.period}
                onclick={() => selectFlow(flow.period)}>{flowLabel(flow.period)}</button></th>
              <td>{display(flow.received)}</td><td>{display(flow.spent)}</td><td>{display(flow.balance, signed)}</td>
              <td>{count.format(flow.transactions)}</td>
            </tr>
          {/each}</tbody>
        </table>
      </div>
      {#if flowPages > 1}
        <div class="inventory-pages" aria-label="Pages des flux">
          <button type="button" disabled={activeFlowPage === 0} onclick={() => { flowPage = activeFlowPage - 1; }}>Précédente</button>
          <span>{activeFlowPage + 1} / {flowPages}</span>
          <button type="button" disabled={activeFlowPage + 1 === flowPages} onclick={() => { flowPage = activeFlowPage + 1; }}>Suivante</button>
        </div>
      {/if}
    </details>
  {/if}
  {#if chartResource && !reversed}<HistoryChart {rows} resource={chartResource} {metric} />{/if}
  {#if !trading && !reversed && activityRows.length}
    <details class="trade-flow">
      <summary>Compteurs de la période</summary>
      <div class="history-counters">
        {#each activityCounters as counter (counter[0])}
          <HistoryChart rows={activityRows} {counter} />
        {/each}
      </div>
      <p>Les compteurs couvrent tous les relevés de la période, même si le tableau est filtré par ressource.</p>
      {#if !showArchive && activityRows.some(row => row.relics != null)}
        <p>Le nombre de reliques ouvertes est estimé à partir des baisses du stock total entre deux relevés.</p>
      {/if}
      {#if resource}
        <button type="button" onclick={() => { resource = ''; page = 0; }}>Voir tous les relevés</button>
      {/if}
    </details>
  {/if}
  {#if trading && rows.length}
    <details class="trade-flow">
      <summary id="trade-items-summary">Bilan par objet · {count.format(matchingItems.length)} objets</summary>
      <p>Les montants et prix moyens proviennent des achats ou ventes d’un seul type d’objet identifié. Les quantités incluent aussi les lots. Une cote du marché est une estimation distincte.</p>
      <p>{display(tradeItems.unallocated)} platine sans attribution par objet
        {#if tradeItems.unidentified} · {display(tradeItems.unidentified)} unité(s) sans identifiant exploitable{/if}
      </p>
      {#if visibleItems.length}
        <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
        <div class="inventory-table trade-items-table" role="region" aria-labelledby="trade-items-summary" tabindex="0">
          <table>
            <thead><tr>
              <th scope="col">Objet</th><th scope="col">Achats</th><th scope="col">Ventes</th>
              <th scope="col">Trocs</th><th scope="col">Observations</th>
            </tr></thead>
            <tbody>{#each visibleItems as item (item.key)}
              <tr>
                <th scope="row">{item.name}<small>{item.identifier}</small></th>
                <td>{display(item.bought)} unité(s)
                  {#if item.spent !== null}
                    <small>{display(item.spent)} pl. payés · {displayAverage(item.spent, item.pricedBought)} pl./u. sur {display(item.pricedBought)} u.</small>
                  {/if}
                </td>
                <td>{display(item.sold)} unité(s)
                  {#if item.received !== null}
                    <small>{display(item.received)} pl. reçus · {displayAverage(item.received, item.pricedSold)} pl./u. sur {display(item.pricedSold)} u.</small>
                  {/if}
                </td>
                <td>{display(item.swappedIn)} reçue(s) · {display(item.swappedOut)} donnée(s)</td>
                <td>{item.other ? `${display(item.other)} unité(s) en contrepartie ou de sens inconnu` : '—'}</td>
              </tr>
            {/each}</tbody>
          </table>
        </div>
      {/if}
      {#if itemPages > 1}
        <div class="inventory-pages" aria-label="Pages des objets échangés">
          <button type="button" disabled={activeItemPage === 0} onclick={() => { itemPage = activeItemPage - 1; }}>Précédente</button>
          <span>{activeItemPage + 1} / {itemPages}</span>
          <button type="button" disabled={activeItemPage + 1 === itemPages} onclick={() => { itemPage = activeItemPage + 1; }}>Suivante</button>
        </div>
      {/if}
    </details>
  {/if}
  {#if trading && !usingLedger && (data?.duplicates || data?.rejected || data?.rejectedItems)}
    <p>{data.duplicates} doublons · {data.rejected} transactions écartées · {data.rejectedItems} objets écartés</p>
  {/if}
  {#if rows.length}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
    <div class="inventory-table history-table" role="region" aria-labelledby="history-results" tabindex="0">
      <table>
        <thead><tr><th scope="col">Date</th>
          {#if trading}
            <th scope="col">Type</th><th scope="col">Objets</th><th scope="col">Platine</th><th scope="col">Crédits</th><th scope="col">Taxe</th>
            {#if usingLedger}<th scope="col">Partenaire</th><th scope="col">Action</th>{/if}
          {:else}
            <th scope="col">{metric === 'delta' ? 'Variation' : 'Solde'}</th><th scope="col">Reliques ouvertes</th><th scope="col">Échanges</th><th scope="col">Jours joués</th>
          {/if}
        </tr></thead>
        <tbody>
          {#each visible as row}
            <tr>
              <th scope="row">{trading ? time.format(new Date(row.date)) : row.date}</th>
              {#if trading}
                <td>{row.kind}</td><td>{row.items.map(item => item.direction + ' · ' + item.name + ' ×' + display(item.quantity)).join(' / ') || '—'}</td>
                <td>{display(row.platinum)}</td><td>{display(row.credits)}</td><td>{display(row.tax)}</td>
                {#if usingLedger}
                  <td>{row.partner ?? '—'}</td>
                  <td><button type="button" disabled={ledgerBusy || Boolean(editRow) || Boolean(pendingImport) || exporting} onclick={event => beginTradeEdit(row, event)}
                    aria-label={`Corriger l’échange du ${time.format(new Date(row.date))}`}>Corriger</button></td>
                {/if}
              {:else}
                <td>{row.resources.filter(entry => !resource || entry.id === resource).map(entry => entry.label + ' ' + display(entry[metric], metric === 'delta' ? signed : count)).join(' · ') || '—'}</td>
                <td>{display(row.relics)}</td><td>{display(row.trades)}</td><td>{display(row.days)}</td>
              {/if}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if pages > 1}
    <div class="inventory-pages">
      <button onclick={() => { page = activePage - 1; }} disabled={activePage === 0}>Précédente</button>
      <span>{activePage + 1} / {pages}</span>
      <button onclick={() => { page = activePage + 1; }} disabled={activePage + 1 === pages}>Suivante</button>
    </div>
  {/if}
{/if}

{/if}

<style>
  .history-import { display: grid; width: fit-content; max-width: 100%; gap: .3rem; margin-block: 1rem; }
  .history-import input { max-width: 100%; }
  .stats-follow .notice:empty { margin: 0; }
  .stats-mode { display: flex; flex-wrap: wrap; gap: .75rem; }
  .session-summary { margin-block: 1rem; }
  .history-export { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: .45rem; }
  .history-dates { min-inline-size: 0; margin: 0 0 1rem; border: 1px solid var(--border); border-radius: 8px; }
  .history-presets, .history-boundaries { display: flex; flex-wrap: wrap; gap: .45rem; }
  .history-boundaries { margin-top: .65rem; }
  .history-boundaries > div { display: grid; gap: .25rem; }
  .history-boundaries label { font-size: .86rem; color: var(--muted); }
  .recent-trades { display: block; margin-block: 1rem; }
  .trade-totals { display: grid; grid-template-columns: repeat(auto-fit, minmax(7rem, 1fr)); gap: .5rem; }
  .trade-totals > div { background: var(--panel); border: 1px solid var(--border); border-radius: 6px; padding: .5rem .65rem; }
  .trade-totals dt { color: var(--muted); }
  .trade-totals dd { margin: .2rem 0 0; font-weight: 650; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
  .trade-flow { margin-block: 1rem; }
  .trade-flow summary { cursor: pointer; }
  .trade-flow-controls { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem; margin-block: .6rem; }
  .trade-flow-table { max-block-size: 45vh; }
  .trade-flow-table table { min-inline-size: 30rem; }
  .trade-flow-table td { font-variant-numeric: tabular-nums; }
  .trade-years-table td, .trade-years-table thead th { white-space: nowrap; font-variant-numeric: tabular-nums; }
  .trade-years-table tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  .trade-items-table { max-block-size: 45vh; }
  .trade-items-table table { min-inline-size: 40rem; }
  .trade-items-table th, .trade-items-table td { vertical-align: top; }
  .trade-items-table tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  .trade-items-table thead { z-index: 1; }
  .trade-items-table small { display: block; color: var(--muted); overflow-wrap: anywhere; }
  .history-table table { min-inline-size: 32rem; }
  .history-table th:first-child { white-space: nowrap; }
  .history-counters { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 22rem), 1fr)); gap: .75rem; }
</style>
