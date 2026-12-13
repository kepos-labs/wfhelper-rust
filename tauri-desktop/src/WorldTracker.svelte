<script>
  import { invoke } from '@tauri-apps/api/core';
  import { addTask, alertTasks, bird3Shard, evidenceAt, matchesTrackerStatus, MAX_TASK_NAME, MAX_TASK_TARGET, MAX_TASKS, nightwaveAccountAt,
    nightwaveTasks, periodEnd, progressAt, removeTask, resetTrackerCustomization, restoreTracker, setNightwaveVisible,
    setTrackerPeriod, setTrackerTarget, trackerTask, upcomingCalendarDays, updateProgress, vendorVisit } from './worldTracker.js';
  import { remaining } from './worldDisplay.js';
  import AdversaryVendors from './AdversaryVendors.svelte';
  import RelicImage from './RelicImage.svelte';
  import WorldWeeklyDetails from './WorldWeeklyDetails.svelte';
  import { trackerWikiArticle } from './worldTrackerWiki.js';

  let { activities, baroVisit, circuitSteel, source, now, evidence, evidenceWarning, nightwaveProgress, nightwaveWarning,
    rotations, onEquipment, onItem, openTracker = undefined } = $props();
  const legacyStorageKey = 'wfhelper-rust:world-tracker-v1';
  const storageKey = 'wfhelper-rust:world-tracker-v2';
  const disclosuresKey = 'wfhelper-rust:world-tracker-collapsed';
  const task = (id, name, period, target = 1) => ({ id, name, period, target });
  const groups = [
    { name: 'Quotidiennes', period: 'daily', tasks: [
      task('sortie', 'Sortie', 'live'),
      task('incursions', 'Incursions de la Route de l’Acier', 'daily', 5),
      task('simaris', 'Synthèse de Simaris', 'daily'),
      task('standing', 'Réputation des syndicats', 'daily'),
      task('focus', 'Focus quotidien', 'daily'),
    ] },
    { name: 'Hebdomadaires', period: 'weekly', tasks: [
      task('archonHunt', 'Chasse à l’Archonte', 'live'),
      task('circuitNormal', 'Circuit normal', 'weekly'),
      task('circuitSteel', 'Circuit de la Route de l’Acier', 'weekly'),
      task('netracells', 'Cellules de Netra', 'weekly', 5),
      task('archimedeaLab', 'Archimédée Profonde', 'live'),
      task('archimedeaHex', 'Archimédée Temporelle', 'live'),
      task('kahl', 'Garnison de Kahl', 'weekly'),
      task('clem', 'Mission de Clem', 'weekly'),
      task('ayatan', 'Chasse au trésor Ayatan', 'weekly'),
      task('descendiaNormal', 'Descendia · Normal', 'live'),
      task('descendiaSteel', 'Descendia · Route de l’Acier', 'live'),
      task('calendar1999', 'Calendrier 1999', 'live'),
      task('steel', 'Offre hebdomadaire de Teshin', 'live'),
    ] },
    { name: 'Vendeurs', tasks: [
      task('palladino', 'Palladino', 'weekly'), task('acrithis', 'Acrithis', 'weekly'),
      task('bird3', 'Oiseau 3', 'weekly'), task('yonta', 'Archimédienne Yonta', 'weekly'),
      task('tenet', 'Armes Principe', 'live'), task('coda', 'Armes Coda', 'live'),
      task('baro', 'Baro Ki’Teer', 'live'), task('varzia', 'Varzia', 'live'), task('darvo', 'Darvo', 'live'),
    ] },
  ];
  const builtIn = groups.flatMap(group => group.tasks);
  const builtInIds = builtIn.map(task => task.id);
  const vendorGroup = groups.find(group => !group.period);
  const weekIds = ['archonHunt', 'circuitNormal', 'circuitSteel', 'netracells', 'steel'];
  const weekTasks = weekIds.map(id => groups[1].tasks.find(task => task.id === id));
  let tracker = $state.raw(load());
  let storageWarning = $state('');
  let formMessage = $state('');
  let wikiWarning = $state('');
  let nameInput = $state(null);
  let customizing = $state(false);
  let customizationToggle = $state(null);
  let status = $state('all');
  let search = $state('');
  const searchTerm = $derived(search.trim().toLocaleLowerCase());
  let collapsed = $state.raw(readCollapsed());
  let expandedTasks = $state({});
  const trackerModified = $derived(tracker.hidden.length > 0 || Object.keys(tracker.periods).length > 0
    || acts.some(actHidden));
  const currentCircuit = $derived(Number.isFinite(source) && source <= now
    && periodEnd('weekly', source) === periodEnd('weekly', now) ? activities?.circuitCalendar : null);
  const acts = $derived(nightwaveTasks(activities?.nightwave, now));
  const alerts = $derived(alertTasks(activities?.alerts, now));
  const visibleAlerts = $derived(alerts.filter(alert => matchesRow(alert, progressAt(tracker.progress, alert, now, alert.end))));
  const season = $derived(activities?.nightwaveSeason);
  const account = $derived(nightwaveAccountAt(nightwaveProgress, season, now));
  const actCategories = ['Quotidiens', 'Hebdomadaires', 'Hebdomadaires élite'];
  const visibleWeek = $derived(rowsFor(groups[1], weekTasks.map(row => trackerTask(tracker, row))
    .filter(row => row.period !== 'daily')));
  const displayedActs = $derived(acts.filter(act => !actHidden(act)));
  const groupedActs = $derived(actCategories.map((name, category) => ({
    name,
    acts: (customizing ? acts : displayedActs).filter(act => (act.daily ? 0 : act.elite ? 2 : 1) === category
      && matchesRow(act, progressAt(tracker.progress, act, now, act.end))),
  })).filter(group => group.acts.length));
  const actPoints = $derived(acts.reduce((sum, act) =>
    sum + (progressAt(tracker.progress, act, now, act.end) === 1 ? act.points ?? 0 : 0), 0));
  const number = new Intl.NumberFormat('fr-FR');

  async function openWiki(id) {
    const page = trackerWikiArticle(id);
    if (!page) return;
    wikiWarning = '';
    try { await invoke('wiki_open_page', { page }); }
    catch { wikiWarning = 'Impossible d’ouvrir cette page du Wiki.'; }
  }

  function read(key) {
    try {
      const value = localStorage.getItem(key);
      return value !== null && value.length <= 64 * 1024 ? JSON.parse(value) : null;
    } catch {
      return null;
    }
  }

  function load() {
    return restoreTracker(read(storageKey), builtInIds, read(legacyStorageKey));
  }

  function readCollapsed() {
    const saved = read(disclosuresKey);
    return Array.isArray(saved) ? saved.filter(id => ['daily', 'weekly', 'vendors', 'nightwave', 'alerts'].includes(id)) : [];
  }

  function saveCollapsed(id, open) {
    if (open !== collapsed.includes(id)) return;
    collapsed = open ? collapsed.filter(entry => entry !== id) : [...collapsed, id];
    try { localStorage.setItem(disclosuresKey, JSON.stringify(collapsed)); } catch {}
  }

  function liveData(id, time = now) {
    if (id === 'steel') return activities?.steel;
    if (id === 'baro' || id === 'varzia') {
      return vendorVisit(id === 'baro' ? baroVisit : activities?.vendors?.varzia, time);
    }
    if (id === 'darvo') return activities?.vendors?.darvo?.find(row => row.end > time);
    if (id.startsWith('descendia') || id === 'calendar1999') {
      return activities?.weeklyRotations?.find(row => row.id === (id === 'calendar1999' ? id : 'descendia'));
    }
    if (id === 'coda' || id === 'tenet') return rotations?.[id] ?? activities?.vendors?.adversary?.[id];
    return activities?.resets?.find(row => row.id === id);
  }

  function isVisible(id) {
    return !tracker.hidden.includes(id);
  }

  function syncStorage(event) {
    if (event.storageArea !== localStorage) return;
    if (!storageWarning && (event.key === storageKey || event.key === null)) tracker = load();
    if (event.key === disclosuresKey || event.key === null) collapsed = readCollapsed();
  }

  function syncBeforeEdit() {
    if (!storageWarning) tracker = load();
  }

  function setVisible(id, visible) {
    syncBeforeEdit();
    const hidden = tracker.hidden.filter(entry => entry !== id);
    if (!visible) hidden.push(id);
    save({ ...tracker, hidden });
  }

  function actHidden(act) {
    return tracker.hiddenActs[act.id] === act.end;
  }

  function changeActVisibility(act, visible) {
    syncBeforeEdit();
    save(setNightwaveVisible(tracker, act, visible, Date.now()));
  }

  function matchesRow(row, current, detail, live) {
    return matchesTrackerStatus(status, current, row.target)
      && (!searchTerm || [row.name, row.detail, detail, live?.boss, live?.reward, ...(row.rewards ?? []),
        ...((live?.missions ?? []).map(mission => [mission.node, mission.type, mission.modifier].filter(Boolean).join(' '))),
        ...((live?.floors ?? []).map(floor => floor.challenge)),
        ...((live?.days ?? []).flatMap(day => day.events.map(event => event.title))),
      ].some(value => typeof value === 'string' && value.toLocaleLowerCase().includes(searchTerm)));
  }

  function tasksFor(group) {
    return [...builtIn, ...tracker.tasks].map(task => trackerTask(tracker, task)).filter(row => {
      if (vendorGroup.tasks.some(task => task.id === row.id)) return group === vendorGroup;
      return row.period === 'live' ? group.tasks.some(task => task.id === row.id) : row.period === group.period;
    });
  }

  function rowsFor(group, rows = tasksFor(group), showHidden = false) {
    if (!showHidden && !isVisible('section:' + (group.period ?? 'vendors'))) return [];
    return rows.filter(row => showHidden || isVisible(row.id)).map(row => {
      const rotation = liveData(row.id);
      const live = rotation?.days ? { ...rotation, days: upcomingCalendarDays(rotation.days, now) } : rotation;
      const end = periodEnd(row.period, now, live?.end);
      const manual = progressAt(tracker.progress, row, now, live?.end);
      const automatic = evidenceAt(evidence, row, now, live?.end);
      const current = manual === null ? null : Math.max(manual, automatic?.count ?? 0);
      return { row, live, end, automatic, current };
    });
  }

  function circuitRewards(id) {
    const mode = id === 'circuitNormal' ? 'normal' : id === 'circuitSteel' ? 'steel' : null;
    return mode ? currentCircuit?.[mode]?.rewards ?? [] : [];
  }

  function steelOfferDetail(offer) {
    const name = offer?.name ?? offer?.reward;
    if (!name) return '';
    const cost = offer.cost;
    return Number.isSafeInteger(cost) && cost >= 0
      ? name + ' · ' + number.format(cost) + ' Essence d’acier'
      : name;
  }

  function details(id) {
    if (id === 'circuitNormal') return activities?.circuitNormal?.join(' · ');
    if (id === 'circuitSteel') return circuitSteel?.join(' · ');
    if (id === 'bird3') return 'Éclat d’Archonte ' + bird3Shard(now);
    if (vendorGroup.tasks.some(task => task.id === id && task.period === 'weekly')) {
      const row = trackerTask(tracker, builtIn.find(task => task.id === id));
      return (row.period === 'daily' ? 'Rappel quotidien dans ' : 'Réinitialisation hebdomadaire dans ') +
        remaining(periodEnd(row.period, now), now);
    }
  }

  function change(task, delta) {
    syncBeforeEdit();
    const base = builtIn.find(row => row.id === task.id);
    if (base) task = trackerTask(tracker, base);
    else if (task.id.startsWith('user-')) {
      task = tracker.tasks.find(row => row.id === task.id);
      if (!task) return;
    }
    const currentTime = Date.now();
    const end = task.end ?? liveData(task.id, currentTime)?.end;
    const manual = progressAt(tracker.progress, task, currentTime, end);
    const automatic = evidenceAt(evidence, task, currentTime, end)?.count ?? 0;
    if (manual === null) return;
    const progress = updateProgress(tracker.progress, task, currentTime, end, Math.max(manual, automatic) - manual + delta);
    if (progress !== tracker.progress) save({ ...tracker, progress });
  }

  function save(next) {
    tracker = next;
    try {
      localStorage.setItem(storageKey, JSON.stringify(restoreTracker(tracker, builtInIds)));
      storageWarning = '';
    } catch {
      storageWarning = 'Modifications conservées pour cette session.';
    }
  }

  function submitTask(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const fields = new FormData(form);
    const name = fields.get('name');
    syncBeforeEdit();
    const next = addTask(tracker, name, fields.get('period'), Number(fields.get('target')));
    if (next === tracker) {
      if (!name?.trim()) {
        nameInput?.setCustomValidity('Saisis un nom de tâche.');
        nameInput?.reportValidity();
        nameInput?.focus();
      } else {
        formMessage = 'Impossible d’ajouter cette tâche.';
      }
      return;
    }
    save(next);
    formMessage = 'Tâche ajoutée · ' + next.tasks.at(-1).name;
    form.reset();
    nameInput?.focus();
  }

  function deleteTask(row) {
    syncBeforeEdit();
    save(removeTask(tracker, row.id));
    formMessage = 'Tâche retirée · ' + row.name;
    (customizing ? nameInput : customizationToggle)?.focus();
  }

  function changePeriod(row, period) {
    syncBeforeEdit();
    const task = builtIn.find(task => task.id === row.id) ?? tracker.tasks.find(task => task.id === row.id);
    if (task) save(setTrackerPeriod(tracker, task, period));
  }

  function changeTarget(row, input) {
    syncBeforeEdit();
    save(setTrackerTarget(tracker, row.id, input.valueAsNumber));
    input.value = tracker.tasks.find(task => task.id === row.id)?.target ?? row.target;
  }

  function resetCustomization() {
    syncBeforeEdit();
    save(resetTrackerCustomization(tracker));
  }
</script>

<svelte:window onstorage={syncStorage} />

{#if openTracker}
  <section class="week-overview" aria-labelledby="week-overview-title" data-world-week-overview>
    <header>
      <h2 id="week-overview-title">Cette semaine</h2>
      <button type="button" onclick={() => openTracker()}>Ouvrir le suivi</button>
    </header>
    <div class="week-resets">
      <span>Réinitialisation quotidienne · {remaining(periodEnd('daily', now), now)}</span>
      <span>Réinitialisation hebdomadaire · {remaining(periodEnd('weekly', now), now)}</span>
    </div>
    <ul class="week-tasks">
      {#each visibleWeek as { row, live, end, automatic, current } (row.id)}
        {@const recap = row.id === 'steel' ? (end === null ? '' : steelOfferDetail(live))
          : [end !== null ? live?.boss : null, end !== null ? live?.reward : null, details(row.id)]
            .filter(Boolean).join(' · ')}
        <li>
          <button type="button" onclick={() => openTracker(row.id)}>
            <div class="week-task-heading">
              <strong>{row.name}</strong>
              <span class:completed={current === row.target} title={current === null ? 'Progression indisponible' : undefined}>
                {current === null ? '—' : current}/{row.target}
              </span>
            </div>
            {#if automatic?.detail}<p>{automatic.detail}</p>{/if}
            {#if recap}<p>{recap}</p>{/if}
            {#if end !== null}<p class="week-task-reset">Réinitialisation dans {remaining(end, now)}</p>{/if}
          </button>
        </li>
      {/each}
    </ul>
  </section>
{:else}
{#if evidenceWarning}<p role="status">{evidenceWarning}</p>{/if}
{#if storageWarning}<p role="status">{storageWarning}</p>{/if}
<div class="tracker-toolbar">
  <p>{activities ? (evidence ? 'Les tâches détectées dans l’inventaire sont mises à jour automatiquement.' :
    'Coche les tâches terminées pour suivre ta progression.') : 'En attente du relevé du monde.'}</p>
  <div class="tracker-fields tracker-filters">
  <div>
    <label for="tracker-search" class="tracker-field-label">Rechercher une tâche</label>
    <input id="tracker-search" type="search" placeholder="Rechercher…" bind:value={search}>
  </div>
  <div>
    <label for="tracker-status" class="tracker-field-label">Progression</label>
    <select id="tracker-status" bind:value={status}>
      <option value="all">Toutes</option>
      <option value="pending">À faire</option>
      <option value="completed">Terminées</option>
      <option value="unavailable">Indisponibles</option>
    </select>
  </div>
  {#if customizing && trackerModified}
    <button type="button" onclick={resetCustomization}>Rétablir les réglages du suivi</button>
  {/if}
  <button type="button" bind:this={customizationToggle} aria-expanded={customizing}
    aria-controls="world-tracker-customize" onclick={() => { customizing = !customizing; }}>
    {customizing ? 'Terminer' : 'Personnaliser le suivi'}
  </button>
  </div>
</div>
{#if wikiWarning}<p role="status">{wikiWarning}</p>{/if}
<div class="tracker-layout">
  <div class="tracker-grid">
    <div class="tracker-column">
      {@render taskGroup(groups[0])}
      {@render nightwaveGroup()}
      {@render alertsGroup()}
    </div>
    <div class="tracker-column">
      {@render taskGroup(groups[1])}
      {@render taskGroup(vendorGroup)}
    </div>
  </div>
</div>
<div class="tracker-customize" id="world-tracker-customize" hidden={!customizing}>
  <form class="tracker-form" aria-label="Ajouter une tâche" onsubmit={submitTask}>
    <div class="tracker-fields">
      <label class="tracker-field-label" for="tracker-name">Nom</label>
      <input id="tracker-name" name="name" required maxlength={MAX_TASK_NAME} bind:this={nameInput}
        placeholder="Nouvelle tâche…" oninput={(event) => event.currentTarget.setCustomValidity('')}>
      <label class="tracker-field-label" for="tracker-period">Fréquence</label>
      <select id="tracker-period" name="period"><option value="daily">Quotidienne</option>
        <option value="weekly">Hebdomadaire</option></select>
      <label for="tracker-target">Objectif</label>
      <input id="tracker-target" name="target" type="number" min="1" max={MAX_TASK_TARGET} value="1" required>
      <button type="submit" disabled={tracker.tasks.length >= MAX_TASKS}>Ajouter</button>
    </div>
    {#if tracker.tasks.length >= MAX_TASKS}<p>Limite de {MAX_TASKS} tâches personnalisées atteinte.</p>{/if}
  </form>
</div>
<p class="tracker-feedback" role="status">{formMessage}</p>
{/if}

{#snippet groupProgress(name, done, total, reset = '')}
  {#if total > 0 || reset}
    <div class="tracker-heading">
      {#if total > 0}
      <span class:completed={done === total}>{done}/{total}</span>
      <progress aria-label={'Tâches terminées · ' + name} value={done} max={total}></progress>
      {/if}
      {#if reset}<span class="tracker-reset">{reset}</span>{/if}
    </div>
  {/if}
{/snippet}

{#snippet taskGroup(group)}
  {@const groupId = group.period ?? 'vendors'}
  {@const hidden = !isVisible('section:' + groupId)}
  {#if !hidden || customizing}
  {@const groupRows = rowsFor(group)}
  {@const rows = (customizing ? rowsFor(group, tasksFor(group), true) : groupRows)
    .filter(({ row, current, live }) => matchesRow(row, current, details(row.id), live))}
  {#if !searchTerm || rows.length}
  <details class="tracker-section" class:tracker-hidden={hidden} open={!collapsed.includes(groupId)}
    ontoggle={(event) => saveCollapsed(groupId, event.currentTarget.open)}>
    <summary>{@render groupTitle(group.name)}</summary>
    <section class="world-tracker" aria-label={group.name}>
    {@render groupProgress(group.name, groupRows.filter(({ row, current }) => current !== null && current >= row.target).length,
      groupRows.length, group.period ? 'Réinitialisation dans ' + remaining(periodEnd(group.period, now), now) : '')}
    {@render groupCustomization(groupId, group.name)}
    <ul class="tracker-list">
      {#each rows as { row, live, end, automatic, current } (row.id)}
        {@const extra = details(row.id)}
        {@const rewards = circuitRewards(row.id)}
        {@const showRotation = end !== null && row.period === 'live'}
        {@const vendorWeapons = (row.id === 'tenet' || row.id === 'coda') && showRotation && live?.weapons?.length}
        {@const hasDetails = rewards.length || (showRotation && (live?.missions?.length
          || live?.days?.length || (row.id !== 'descendiaSteel' && live?.floors?.length) || vendorWeapons))}
        <li id={'tracker-task-' + row.id} tabindex="-1" class:tracker-hidden={!isVisible(row.id)}>
          <div class="tracker-control">
            <label class="tracker-task-name" class:tracker-task-complete={current === row.target}>
              <input id={'tracker-' + row.id} type="checkbox" checked={current === row.target}
                aria-label={row.name} data-task={row.id}
                title={current === null ? 'Progression indisponible pour ce relevé' : undefined}
                disabled={current === null || (automatic?.count ?? 0) >= row.target}
                onchange={(event) => change(row, event.currentTarget.checked ? row.target : -row.target)}>
              <span>
                <span>{row.name}</span>
                {#if extra}<small>{extra}</small>{/if}
                {#if automatic?.detail}<small>{automatic.detail}</small>{/if}
                {#if showRotation}
                  {#if row.id === 'baro' || row.id === 'varzia'}
                    {@const visitDetail = [live.location, live.offerCount == null ? null :
                      number.format(live.offerCount) + (live.offerCount > 1 ? ' offres' : ' offre')].filter(Boolean).join(' · ')}
                    {#if visitDetail}<small>{visitDetail}</small>{/if}
                  {:else if row.id === 'darvo'}
                    <small>{[live.name, live.salePrice == null ? null : number.format(live.salePrice) + ' platinum',
                      live.discount == null ? null : '−' + number.format(live.discount) + ' %',
                      live.remainingStock == null ? null : number.format(live.remainingStock) + ' en stock'].filter(Boolean).join(' · ')}</small>
                  {:else if row.id === 'steel'}
                    {@const offer = steelOfferDetail(live)}
                    {#if offer}<small>{offer}</small>{/if}
                  {:else if live?.boss || live?.reward || live?.season}
                    <small>{[live?.boss, live?.reward, live?.season].filter(Boolean).join(' · ')}</small>
                  {/if}
                {/if}
              </span>
            </label>
            {#if row.target > 1}
              <div class="tracker-counter" role="group" aria-label={row.name}>
                <button type="button" aria-label={'Diminuer · ' + row.name} onclick={() => change(row, -1)} disabled={!current || current <= (automatic?.count ?? 0)}>−</button>
                <span aria-live="polite">{current ?? '—'}/{row.target}</span>
                <button type="button" aria-label={'Augmenter · ' + row.name} onclick={() => change(row, 1)}
                  disabled={current === null || current === row.target}>+</button>
              </div>
            {/if}
            {#if showRotation}<span class="tracker-expiry">{remaining(live?.countdownEnd ?? end, now)}</span>{/if}
            {#if hasDetails}
              <button type="button" class="tracker-icon" aria-label={(expandedTasks[row.id] ? 'Replier ' : 'Développer ') + row.name}
                aria-expanded={Boolean(expandedTasks[row.id])}
                onclick={() => { expandedTasks[row.id] = !expandedTasks[row.id]; }}>{expandedTasks[row.id] ? '▾' : '▸'}</button>
            {/if}
            {#if trackerWikiArticle(row.id)}
              <button type="button" class="tracker-icon" title="Ouvrir le Wiki"
                aria-label={'Ouvrir le Wiki pour ' + row.name} onclick={() => openWiki(row.id)}>
                <svg viewBox="0 0 16 16" width="12" height="12" fill="currentColor" aria-hidden="true">
                  <path d="M9 2h5v5l-1.8-1.8L8.4 9 7 7.6l3.8-3.8L9 2zM4 4h3v1.5H4v7h7V9.5h1.5V13a.5.5 0 0 1-.5.5H4A1.5 1.5 0 0 1 2.5 12V5.5A1.5 1.5 0 0 1 4 4z" />
                </svg>
              </button>
            {/if}
            {#if customizing}
              {@render editTask(row)}
            {/if}
          </div>
          {#if hasDetails && expandedTasks[row.id]}
            <div class="tracker-task-info">
              {#if rewards.length}
                <ul class="tracker-rewards">
                  {#each rewards as reward (reward.id ?? reward.name)}
                    <li>
                      {#if onItem && reward.id}
                        <button type="button" onclick={() => onItem(reward)}>
                          <RelicImage image={reward.image} fallback={reward.fallbackImage} size={48} />
                          {reward.name}
                        </button>
                      {:else}{reward.name}{/if}
                    </li>
                  {/each}
                </ul>
              {/if}
              {#if vendorWeapons}
                <AdversaryVendors sellerId={row.id} rotations={{ [row.id]: live }} {now} {onEquipment} {onItem} />
              {/if}
              {#if row.id !== 'descendiaSteel'}<WorldWeeklyDetails rotation={live} {onItem} embedded />{/if}
              {#if live?.missions?.length}
                  <ol>{#each live.missions as mission}
                    <li>{[mission.type, mission.node, mission.modifier].filter(Boolean).join(' · ')}</li>
                  {/each}</ol>
              {/if}
            </div>
          {/if}
        </li>
      {:else}
        <li>Aucune tâche à afficher.</li>
      {/each}
    </ul>
    </section>
  </details>
  {/if}
  {/if}
{/snippet}

{#snippet groupTitle(name)}
  <svg class="tracker-disclosure" viewBox="0 0 12 12" aria-hidden="true">
    <polygon points="2,3 10,3 6,9" fill="currentColor" />
  </svg>
  {name}
{/snippet}

{#snippet groupCustomization(id, name)}
  {#if customizing}
    {@const section = 'section:' + id}
    <div class="tracker-group-customization">
      <label><input type="checkbox" checked={isVisible(section)}
        onchange={(event) => setVisible(section, event.currentTarget.checked)}> Afficher {name}</label>
    </div>
  {/if}
{/snippet}

{#snippet editTask(row)}
  {#if row.period === 'daily' || row.period === 'weekly'}
    <select aria-label={'Fréquence de ' + row.name} value={row.period}
      onchange={(event) => changePeriod(row, event.currentTarget.value)}>
      <option value="daily">Quotidienne</option>
      <option value="weekly">Hebdomadaire</option>
    </select>
  {/if}
  <button type="button" class="tracker-icon" aria-label={(isVisible(row.id) ? 'Masquer ' : 'Afficher ') + row.name}
    onclick={() => setVisible(row.id, !isVisible(row.id))}>{isVisible(row.id) ? '×' : '+'}</button>
  {#if row.id.startsWith('user-')}
    <input class="tracker-task-target" aria-label={'Objectif de ' + row.name} type="number" min="1" max={MAX_TASK_TARGET} value={row.target}
      onchange={(event) => changeTarget(row, event.currentTarget)}>
    <button type="button" class="tracker-icon" onclick={() => deleteTask(row)}
      aria-label={'Retirer la tâche ' + row.name}>−</button>
  {/if}
{/snippet}

{#snippet nightwaveGroup()}
{#if (!searchTerm || groupedActs.length) && (customizing || (isVisible('section:nightwave') && (displayedActs.length || account?.standing != null || nightwaveWarning)))}
<details class="tracker-section" class:tracker-hidden={!isVisible('section:nightwave')}
  open={!collapsed.includes('nightwave')} ontoggle={(event) => saveCollapsed('nightwave', event.currentTarget.open)}>
  <summary>{@render groupTitle('Ondes nocturnes')}</summary>
<section class="world-tracker" aria-label="Ondes nocturnes">
  {@render groupProgress('Ondes nocturnes', displayedActs.filter(act => progressAt(tracker.progress, act, now, act.end) === 1).length,
    displayedActs.length, season?.start <= now && now < season.end ? 'Saison ' + season.number + ' · Fin dans ' + remaining(season.end, now) : '')}
  {@render groupCustomization('nightwave', 'Ondes nocturnes')}
  {#if account?.standing != null}
    <p>{number.format(account.standing)} points de réputation relevés dans l’inventaire</p>
  {/if}
  {#if nightwaveWarning}<p role="status">{nightwaveWarning}</p>{/if}
  {#if acts.length}
    <p role="status">{number.format(actPoints)} points dans les défis cochés</p>
    {#each groupedActs as group (group.name)}
      <h3 class="tracker-subheading">{group.name}</h3>
      <ul class="tracker-list">
      {#each group.acts as act (act.id)}
        {@const partial = account?.acts?.[act.id]}
        <li class:tracker-hidden={actHidden(act)}>
          <div class="tracker-control">
            <label class="tracker-task-name" class:tracker-task-complete={progressAt(tracker.progress, act, now, act.end) === 1}>
              <input type="checkbox" aria-label={act.name} checked={progressAt(tracker.progress, act, now, act.end) === 1}
                onchange={(event) => change(act, event.currentTarget.checked ? 1 : -1)}>
              <span>{act.name}{#if act.detail}<small>{act.detail}</small>{/if}</span>
            </label>
            {#if partial?.end === act.end && partial.end > now}
              <span class="tracker-expiry">{number.format(partial.current)}/{number.format(partial.required)}</span>
            {/if}
            {#if act.points != null}<span class="tracker-expiry">{number.format(act.points)} points</span>{/if}
            <span class="tracker-expiry">{remaining(act.end, now)}</span>
            {#if customizing}
              <button type="button" class="tracker-icon" aria-label={(actHidden(act) ? 'Afficher ' : 'Masquer ') + act.name}
                onclick={() => changeActVisibility(act, actHidden(act))}>{actHidden(act) ? '+' : '×'}</button>
            {/if}
          </div>
        </li>
      {/each}
      </ul>
    {:else}
      <p>{displayedActs.length ? 'Aucun défi ne correspond aux filtres.' : 'Tous les défis actifs sont masqués.'}</p>
    {/each}
  {:else}
    <p>Aucun défi actif dans le relevé disponible.</p>
  {/if}
</section>
</details>
{/if}
{/snippet}

{#snippet alertsGroup()}
{#if (!searchTerm || visibleAlerts.length) && (customizing || (isVisible('section:alerts') && alerts.length))}
  <details class="tracker-section" class:tracker-hidden={!isVisible('section:alerts')}
    open={!collapsed.includes('alerts')} ontoggle={(event) => saveCollapsed('alerts', event.currentTarget.open)}>
    <summary>{@render groupTitle('Alertes')}</summary>
  <section class="world-tracker" aria-label="Alertes">
    {@render groupProgress('Alertes', alerts.filter(alert => progressAt(tracker.progress, alert, now, alert.end) === 1).length, alerts.length)}
    {@render groupCustomization('alerts', 'Alertes')}
    <ul class="tracker-list">
      {#each visibleAlerts as alert (alert.id)}
        <li>
          <div class="tracker-control">
            <label class="tracker-task-name" class:tracker-task-complete={progressAt(tracker.progress, alert, now, alert.end) === 1}>
              <input type="checkbox" aria-label={alert.name} checked={progressAt(tracker.progress, alert, now, alert.end) === 1}
                onchange={(event) => change(alert, event.currentTarget.checked ? 1 : -1)}>
              <span>{alert.name}{#if alert.rewards?.length}<small>{alert.rewards.join(' · ')}</small>{/if}</span>
            </label>
            {#if alert.minLevel != null && alert.maxLevel != null}
              <span class="tracker-expiry">Niveau {alert.minLevel === alert.maxLevel ? alert.minLevel : alert.minLevel + '–' + alert.maxLevel}</span>
            {/if}
            <span class="tracker-expiry">{remaining(alert.end, now)}</span>
          </div>
        </li>
      {:else}
        <li>{alerts.length ? 'Aucune alerte ne correspond aux filtres.' : 'Aucune alerte active dans le relevé disponible.'}</li>
      {/each}
    </ul>
  </section>
  </details>
{/if}
{/snippet}

<style>
  .week-overview { container: world-week / inline-size; padding-block: .85rem; }
  .week-overview header { align-items: center; flex-wrap: wrap; gap: .5rem; margin-block-end: .75rem; }
  .week-overview header button { padding: .25rem .55rem; font-size: var(--type-small); }
  .week-overview h2 { margin: 0; font-size: 1rem; }
  .week-resets { display: flex; flex-wrap: wrap; gap: .25rem 1.25rem; margin-block-end: .75rem; color: var(--muted); font-size: var(--type-small); }
  .week-tasks { display: grid; grid-template-columns: minmax(0, 1fr); gap: .5rem; padding: 0; margin: 0; list-style: none; }
  @container world-week (inline-size >= 36rem) {
    .week-tasks { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  @container world-week (inline-size >= 66rem) {
    .week-tasks { grid-template-columns: repeat(5, minmax(0, 1fr)); }
  }
  .week-tasks button { display: flex; flex-direction: column; inline-size: 100%; block-size: 100%; padding: .75rem; background: var(--reward-card); border: 1px solid var(--border); border-radius: .5rem; text-align: start; font-weight: normal; }
  .week-tasks button:hover { border-color: var(--accent); }
  .week-task-heading { display: flex; align-items: flex-start; justify-content: space-between; gap: .5rem; inline-size: 100%; }
  .week-task-heading strong { min-inline-size: 0; font-size: max(12px, .875rem); overflow-wrap: anywhere; }
  .week-task-heading span, .week-tasks p { color: var(--muted); font-size: var(--type-small); }
  .week-task-heading span { flex-shrink: 0; font-variant-numeric: tabular-nums; }
  .week-tasks p { margin: .4rem 0 0; overflow-wrap: anywhere; }
  .week-tasks .week-task-reset { padding-block-start: .25rem; }
  .week-task-heading .completed { color: var(--success, #a5d296); }
  .tracker-heading .completed { color: var(--accent); }
  .tracker-grid { display: grid; grid-template-columns: minmax(0, 1fr); column-gap: 1.5rem; align-items: start; }
  @media (width >= 1100px) {
    .tracker-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .tracker-column { min-inline-size: 0; }
  .tracker-section { padding-block: .35rem .85rem; }
  .tracker-section > summary {
    display: flex;
    align-items: center;
    gap: .4rem;
    inline-size: fit-content;
    font: 700 var(--type-small)/1 var(--electron-display, sans-serif);
    letter-spacing: .08em;
    margin-block-end: .55rem;
    list-style: none;
    cursor: pointer;
  }
  .tracker-section > summary::-webkit-details-marker { display: none; }
  .tracker-disclosure { flex: none; display: block; inline-size: .8rem; block-size: .8rem; color: var(--muted); }
  .tracker-section:not([open]) .tracker-disclosure { transform: rotate(-90deg); }
  @media (prefers-reduced-motion: no-preference) {
    .tracker-disclosure { transition: transform .15s ease; }
  }
  .world-tracker { border: 1px solid var(--border); border-radius: .4rem; background: var(--panel); min-inline-size: 0; overflow-wrap: anywhere; }
  .world-tracker > :not(.tracker-heading, .tracker-list) { margin-inline: .8rem; }
  .world-tracker > p:last-child { margin-block-end: .65rem; }
  .tracker-heading { display: flex; flex-wrap: wrap; align-items: center; gap: .3rem .6rem; padding: .42rem .75rem; background: color-mix(in srgb, var(--sidebar) 45%, transparent); border-block-end: 1px solid var(--border); border-radius: .4rem .4rem 0 0; color: var(--muted); font-size: var(--type-caption); font-variant-numeric: tabular-nums; }
  .tracker-heading progress { flex: 1 1 2rem; min-inline-size: 1rem; block-size: 3px; appearance: none; border: 0; border-radius: 2px; background: color-mix(in srgb, var(--border) 55%, transparent); accent-color: var(--accent); }
  .tracker-heading progress::-webkit-progress-bar { background: transparent; }
  .tracker-heading progress::-webkit-progress-value { background: var(--accent); }
  .tracker-heading progress::-moz-progress-bar { background: var(--accent); }
  .tracker-reset { margin-inline-start: auto; }
  .tracker-form { margin-block: .8rem .15rem; }
  .tracker-fields { display: flex; flex-wrap: wrap; align-items: end; gap: .55rem; }
  .tracker-fields input[type='number'] { inline-size: 4.5rem; }
  .tracker-toolbar { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center; gap: .55rem 1rem; margin-block-end: .75rem; }
  .tracker-toolbar p { color: var(--muted); font-size: max(12px, .875rem); margin: 0; }
  .tracker-filters { margin-inline-start: auto; }
  .tracker-filters :is(input, select, button), .tracker-form :is(input, select, button),
  .tracker-control :is(input[type='number'], select) { padding: .28rem .55rem; font-size: var(--type-small); }
  .tracker-filters > div { min-inline-size: 0; }
  .tracker-filters input, .tracker-form input { max-inline-size: 100%; }
  .tracker-customize { margin-block: .65rem .85rem; }
  .tracker-form .tracker-fields { align-items: center; }
  .tracker-group-customization { padding-block: .3rem; font-size: var(--type-small); }
  .tracker-hidden > summary, .tracker-hidden .tracker-task-name { opacity: .58; }
  .tracker-task-target { inline-size: 4rem; }
  .tracker-field-label { position: absolute; clip-path: inset(50%); inline-size: 1px; block-size: 1px; overflow: hidden; white-space: nowrap; }
  .tracker-feedback:empty { margin: 0; }
  .tracker-list { list-style: none; padding: 0; margin: 0; }
  .tracker-list > li { padding: .32rem .75rem; }
  .tracker-list > li + li { border-block-start: 1px solid color-mix(in srgb, var(--border) 50%, transparent); }
  .tracker-list > li:hover { background: color-mix(in srgb, var(--accent) 4%, transparent); }
  .tracker-control, .tracker-counter { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
  .tracker-control { min-block-size: 1.43rem; font-size: var(--type-small); }
  .tracker-task-name { display: flex; flex: 1 1 auto; min-inline-size: 7rem; align-items: center; gap: .55rem; cursor: pointer; }
  .tracker-task-name small { display: block; color: var(--muted); font-size: var(--type-caption); }
  .tracker-task-complete { color: var(--muted); text-decoration: line-through; }
  .tracker-control input { flex-shrink: 0; margin: 0; accent-color: var(--accent); }
  @media (forced-colors: none) {
    .tracker-control input[type='checkbox'] {
      appearance: none;
      display: inline-grid;
      place-content: center;
      inline-size: 1rem;
      block-size: 1rem;
      padding: 0;
      border: 1px solid var(--border);
      border-radius: .25rem;
      background: var(--control);
      cursor: pointer;
    }
    .tracker-control input[type='checkbox']::after {
      content: '';
      inline-size: .55rem;
      block-size: .3rem;
      border: solid var(--sidebar);
      border-width: 0 0 2px 2px;
      transform: translateY(-15%) rotate(-45deg);
      visibility: hidden;
    }
    .tracker-control input[type='checkbox']:checked { background: var(--accent); border-color: var(--accent); }
    .tracker-control input[type='checkbox']:checked::after { visibility: visible; }
    .tracker-control input[type='checkbox']:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
    .tracker-control input[type='checkbox']:disabled { opacity: .45; cursor: not-allowed; }
    .tracker-control input[type='checkbox']:checked:disabled {
      opacity: 1;
      box-shadow: 0 0 6px color-mix(in srgb, var(--accent) 55%, transparent);
    }
  }
  .tracker-control button { min-inline-size: 1.32rem; padding: 0 .2rem; font-size: var(--type-small); }
  .tracker-icon { display: inline-grid; place-items: center; min-block-size: 1.3rem; color: var(--muted); }
  .tracker-expiry { color: var(--muted); font-size: var(--type-caption); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .tracker-subheading { margin-block: 0; padding-block: .3rem; color: var(--muted); font-size: var(--type-small); text-transform: uppercase; }
  .tracker-task-info { margin-block-start: .35rem; margin-inline-start: .43rem; padding-inline-start: .9rem; border-inline-start: 2px solid var(--accent); }
  .tracker-task-info :is(ul, ol) { margin-block: .4rem; }
  .tracker-rewards { display: flex; flex-wrap: wrap; gap: .45rem; padding: 0; list-style: none; }
  .tracker-rewards button { display: grid; justify-items: center; min-inline-size: 5rem; padding: .3rem; font-size: var(--type-small); }
</style>
