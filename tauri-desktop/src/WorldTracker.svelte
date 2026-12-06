<script>
  import { invoke } from '@tauri-apps/api/core';
  import { addTask, alertTasks, bird3Shard, evidenceAt, matchesTrackerStatus, MAX_TASK_NAME, MAX_TASK_TARGET, MAX_TASKS, nightwaveAccountAt,
    nightwaveTasks, periodEnd, progressAt, removeTask, resetTrackerCustomization, restoreTracker, setNightwaveVisible,
    setTrackerPeriod, setTrackerTarget, trackerTask, updateProgress, vendorVisit } from './worldTracker.js';
  import { remaining } from './worldDisplay.js';
  import AdversaryVendors from './AdversaryVendors.svelte';
  import WorldWeeklyDetails from './WorldWeeklyDetails.svelte';
  import { trackerWikiArticle } from './worldTrackerWiki.js';

  let { activities, baroVisit, circuitSteel, now, evidence, evidenceWarning, nightwaveProgress, nightwaveWarning,
    rotations, onEquipment, openTracker = undefined } = $props();
  const legacyStorageKey = 'wfhelper-rust:world-tracker-v1';
  const storageKey = 'wfhelper-rust:world-tracker-v2';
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
      task('baro', 'Baro Ki’Teer', 'live'), task('varzia', 'Varzia', 'live'), task('darvo', 'Darvo', 'live'),
      task('coda', 'Armes Coda', 'live'), task('tenet', 'Armes Principe', 'live'),
    ] },
  ];
  const builtIn = groups.flatMap(group => group.tasks);
  const builtInIds = builtIn.map(task => task.id);
  const vendorGroup = groups.find(group => !group.period);
  const sections = [
    ...groups.map(group => ({ id: 'section:' + (group.period ?? 'vendors'), name: group.name, group })),
    { id: 'section:nightwave', name: 'Ondes nocturnes' },
    { id: 'section:alerts', name: 'Alertes' },
  ];
  const weekIds = ['archonHunt', 'circuitNormal', 'circuitSteel', 'netracells', 'steel'];
  const weekTasks = weekIds.map(id => groups[1].tasks.find(task => task.id === id));
  let tracker = $state.raw(load());
  let storageWarning = $state('');
  let formMessage = $state('');
  let wikiWarning = $state('');
  let nameInput = $state(null);
  let status = $state('all');
  let search = $state('');
  const acts = $derived(nightwaveTasks(activities?.nightwave, now));
  const alerts = $derived(alertTasks(activities?.alerts, now));
  const visibleAlerts = $derived(alerts.filter(alert => matchesRow(alert, progressAt(tracker.progress, alert, now, alert.end))));
  const season = $derived(activities?.nightwaveSeason);
  const account = $derived(nightwaveAccountAt(nightwaveProgress, season, now));
  const actCategories = ['Quotidiens', 'Hebdomadaires', 'Hebdomadaires élite'];
  const visibleWeek = $derived(rowsFor(groups[1], weekTasks.map(row => trackerTask(tracker, row))
    .filter(row => row.period !== 'daily'), false));
  const displayedActs = $derived(acts.filter(act => !actHidden(act)));
  const groupedActs = $derived(actCategories.map((name, category) => ({
    name,
    acts: displayedActs.filter(act => (act.daily ? 0 : act.elite ? 2 : 1) === category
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
    if (!storageWarning && event.storageArea === localStorage && (event.key === storageKey || event.key === null)) tracker = load();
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

  function matchesRow(row, current) {
    return row.name.toLocaleLowerCase().includes(search.trim().toLocaleLowerCase())
      && matchesTrackerStatus(status, current, row.target);
  }

  function tasksFor(group) {
    return [...builtIn, ...tracker.tasks].map(task => trackerTask(tracker, task)).filter(row => {
      if (vendorGroup.tasks.some(task => task.id === row.id)) return group === vendorGroup;
      return row.period === 'live' ? group.tasks.some(task => task.id === row.id) : row.period === group.period;
    });
  }

  function rowsFor(group, rows = tasksFor(group), filter = true) {
    if (!isVisible('section:' + (group.period ?? 'vendors'))) return [];
    return rows.filter(row => isVisible(row.id)).map(row => {
      const live = liveData(row.id);
      const end = periodEnd(row.period, now, live?.end);
      const manual = progressAt(tracker.progress, row, now, live?.end);
      const automatic = evidenceAt(evidence, row, now, live?.end);
      const current = manual === null ? null : Math.max(manual, automatic?.count ?? 0);
      return { row, live, end, automatic, current };
    }).filter(({ row, current }) => !filter || matchesRow(row, current));
  }

  function details(id) {
    if (id === 'circuitNormal') return activities?.circuitNormal?.join(' · ');
    if (id === 'circuitSteel') return circuitSteel?.join(' · ');
    if (id === 'netracells') return 'Impulsions de recherche partagées avec les deux Archimédées.';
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
    nameInput?.focus();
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
  <section class="week-overview" aria-labelledby="week-overview-title">
    <header>
      <div>
        <h2 id="week-overview-title">Cette semaine</h2>
        <p>Réinitialisation quotidienne dans {remaining(periodEnd('daily', now), now)} · Hebdomadaire dans {remaining(periodEnd('weekly', now), now)}</p>
      </div>
      <button type="button" onclick={() => openTracker()}>Ouvrir le suivi</button>
    </header>
    <ul class="week-tasks">
      {#each visibleWeek as { row, live, end, automatic, current } (row.id)}
        <li>
          <button type="button" onclick={() => openTracker(row.id)}>
            <strong>{row.name}</strong>
            <span class:completed={current === row.target}>{current === null ? 'Progression indisponible' : current + ' / ' + row.target}</span>
            {#if automatic?.detail}<span>{automatic.detail}</span>{/if}
            {#if (end !== null && (live?.boss || live?.reward || (row.id === 'steel' && live?.name))) || details(row.id)}
              <span>{[end !== null ? live?.boss ?? (row.id === 'steel' ? live?.name : null) : null,
                end !== null ? live?.reward : null, details(row.id)].filter(Boolean).join(' · ')}</span>
            {/if}
            <span>{end === null ? 'Rotation indisponible' : remaining(end, now)}</span>
          </button>
        </li>
      {/each}
    </ul>
  </section>
{:else}
<p>Le suivi combine les données de l’inventaire et les pointages enregistrés sur cet appareil.</p>
{#if evidenceWarning}<p role="status">{evidenceWarning}</p>{/if}
{#if storageWarning}<p role="status">{storageWarning}</p>{/if}
<form class="tracker-form" aria-labelledby="tracker-add-title" onsubmit={submitTask}>
  <h2 id="tracker-add-title">Ajouter une tâche</h2>
  <div class="tracker-fields">
    <div><label for="tracker-name">Nom</label>
      <input id="tracker-name" name="name" required maxlength={MAX_TASK_NAME} bind:this={nameInput}
        oninput={(event) => event.currentTarget.setCustomValidity('')}></div>
    <div><label for="tracker-period">Fréquence</label>
      <select id="tracker-period" name="period"><option value="daily">Quotidienne</option>
        <option value="weekly">Hebdomadaire</option></select></div>
    <div><label for="tracker-target">Nombre à faire</label>
      <input id="tracker-target" name="target" type="number" min="1" max={MAX_TASK_TARGET} value="1" required></div>
    <button type="submit" disabled={tracker.tasks.length >= MAX_TASKS}>Ajouter</button>
  </div>
  {#if tracker.tasks.length >= MAX_TASKS}<p>Limite de {MAX_TASKS} tâches personnalisées atteinte.</p>{/if}
  <p role="status">{formMessage}</p>
</form>
<div class="tracker-fields">
  <div>
    <label for="tracker-search">Rechercher une tâche</label>
    <input id="tracker-search" type="search" bind:value={search}>
  </div>
  <div>
    <label for="tracker-status">Progression</label>
    <select id="tracker-status" bind:value={status}>
      <option value="all">Toutes</option>
      <option value="pending">À faire</option>
      <option value="completed">Terminées</option>
      <option value="unavailable">Indisponibles</option>
    </select>
  </div>
</div>
<details class="tracker-customize">
  <summary>Personnaliser le suivi</summary>
  <button type="button" disabled={!tracker.hidden.length && !Object.keys(tracker.periods).length && !acts.some(actHidden)}
    onclick={resetCustomization}>Rétablir la visibilité et les fréquences par défaut</button>
  <div class="tracker-fields">
    {#each sections as section (section.id)}
      <fieldset>
        <legend>{section.name}</legend>
        <div>
          <input id={'visibility-' + section.id} type="checkbox" checked={isVisible(section.id)}
            onchange={(event) => setVisible(section.id, event.currentTarget.checked)}>
          <label for={'visibility-' + section.id}>Afficher {section.name}</label>
        </div>
        {#if section.group}
          {#each tasksFor(section.group) as row (row.id)}
            <div class="tracker-custom-row">
              <input id={'visibility-' + row.id} type="checkbox" checked={isVisible(row.id)}
                onchange={(event) => setVisible(row.id, event.currentTarget.checked)}>
              <label for={'visibility-' + row.id}>{row.name}</label>
              {#if row.period === 'daily' || row.period === 'weekly'}
                <label for={'period-' + row.id} class="tracker-field-label">Fréquence de {row.name}</label>
                <select id={'period-' + row.id} value={row.period}
                  onchange={(event) => changePeriod(row, event.currentTarget.value)}>
                  <option value="daily">Quotidienne</option>
                  <option value="weekly">Hebdomadaire</option>
                </select>
              {/if}
              {#if row.id.startsWith('user-')}
                <label for={'target-' + row.id} class="tracker-field-label">Objectif de {row.name}</label>
                <input id={'target-' + row.id} type="number" min="1" max={MAX_TASK_TARGET} value={row.target}
                  onchange={(event) => changeTarget(row, event.currentTarget)}>
              {/if}
            </div>
          {/each}
        {:else if section.id === 'section:nightwave'}
          {#each acts as act (act.id)}
            <div class="tracker-custom-row">
              <input id={'visibility-' + act.id} type="checkbox" checked={!actHidden(act)}
                onchange={(event) => changeActVisibility(act, event.currentTarget.checked)}>
              <label for={'visibility-' + act.id}>{act.name}</label>
            </div>
          {/each}
        {/if}
      </fieldset>
    {/each}
  </div>
</details>
{#each groups as group (group.name)}
  {@const rows = rowsFor(group)}
  {#if isVisible('section:' + (group.period ?? 'vendors'))}
  <section class="world-tracker" aria-label={group.name}>
    <h2>{group.name}</h2>
    {#if group.period}<p>Réinitialisation UTC dans {remaining(periodEnd(group.period, now), now)}</p>{/if}
    <ul class="tracker-list">
      {#each rows as { row, live, end, automatic, current } (row.id)}
        <li id={'tracker-task-' + row.id} tabindex="-1">
          <div class="tracker-control">
            {#if row.target === 1}
              <input id={'tracker-' + row.id} type="checkbox" checked={current === 1}
                disabled={current === null || automatic?.count === 1} onchange={(event) => change(row, event.currentTarget.checked ? 1 : -1)}>
              <label for={'tracker-' + row.id}>{row.name}</label>
            {:else}
              <span>{row.name}</span>
              <div class="tracker-counter" role="group" aria-label={row.name}>
                <button type="button" aria-label={'Diminuer · ' + row.name} onclick={() => change(row, -1)} disabled={!current || current <= (automatic?.count ?? 0)}>−</button>
                <span aria-live="polite">{current ?? 0} / {row.target}</span>
                <button type="button" aria-label={'Augmenter · ' + row.name} onclick={() => change(row, 1)} disabled={current === row.target}>+</button>
              </div>
            {/if}
            {#if row.id.startsWith('user-')}
              <button type="button" class="tracker-remove" onclick={() => deleteTask(row)}
                aria-label={'Retirer la tâche ' + row.name}>Retirer</button>
            {/if}
            {#if trackerWikiArticle(row.id)}
              <button type="button" aria-label={'Ouvrir le Wiki pour ' + row.name} onclick={() => openWiki(row.id)}>Wiki</button>
            {/if}
          </div>
          {#if details(row.id)}<p>{details(row.id)}</p>{/if}
          {#if automatic?.detail}<p>{automatic.detail}</p>{/if}
          {#if row.period === 'live'}
            {#if end === null}
              <p>Rotation indisponible · actualise le relevé.</p>
            {:else}
              {#if row.id === 'baro' || row.id === 'varzia'}
                <p>{[live.location, live.offerCount == null ? null :
                  number.format(live.offerCount) + (live.offerCount > 1 ? ' offres' : ' offre'),
                  (live.active ? 'Fin dans ' : 'Arrivée dans ') + remaining(live.countdownEnd, now)].filter(Boolean).join(' · ')}</p>
              {:else if row.id === 'darvo'}
                <p>{[live.name, live.salePrice == null ? null : number.format(live.salePrice) + ' platinum',
                  live.discount == null ? null : '−' + number.format(live.discount) + ' %',
                  live.remainingStock == null ? null : number.format(live.remainingStock) + ' en stock',
                  'Fin dans ' + remaining(end, now)].filter(Boolean).join(' · ')}</p>
              {:else}
                <p>{[live?.boss ?? (row.id === 'steel' ? live?.name : null), live?.reward,
                  live?.season, remaining(end, now)].filter(Boolean).join(' · ')}</p>
              {/if}
              {#if row.id !== 'descendiaSteel'}<WorldWeeklyDetails rotation={live} />{/if}
              {#if live?.missions?.length}
                <details>
                  <summary>Missions de {row.name}</summary>
                  <ol>{#each live.missions as mission}
                    <li>{[mission.type, mission.node, mission.modifier].filter(Boolean).join(' · ')}</li>
                  {/each}</ol>
                </details>
              {/if}
            {/if}
          {/if}
        </li>
      {:else}
        <li>Aucune tâche à afficher.</li>
      {/each}
    </ul>
    {#if !group.period}
      <details>
        <summary>Voir les armes et les bonus des vendeurs</summary>
        <AdversaryVendors {rotations} {now} {onEquipment} />
      </details>
    {/if}
  </section>
  {/if}
{/each}
{#if wikiWarning}<p role="status">{wikiWarning}</p>{/if}

{#if isVisible('section:nightwave')}
<section class="world-tracker" aria-labelledby="tracker-nightwave">
  <h2 id="tracker-nightwave">Ondes nocturnes</h2>
  {#if season?.start <= now && now < season.end}
    <p>Saison {season.number} · Fin dans {remaining(season.end, now)}</p>
  {/if}
  {#if account?.standing != null}
    <p>{number.format(account.standing)} points de réputation relevés dans l’inventaire</p>
  {/if}
  {#if nightwaveWarning}<p role="status">{nightwaveWarning}</p>{/if}
  {#if acts.length}
    <p role="status">{number.format(actPoints)} points dans les défis cochés</p>
    {#each groupedActs as group (group.name)}
      <h3>{group.name}</h3>
      <ul class="tracker-list">
      {#each group.acts as act (act.id)}
        {@const partial = account?.acts?.[act.id]}
        <li>
          <div class="tracker-control">
            <input id={'tracker-' + act.id} type="checkbox"
              checked={progressAt(tracker.progress, act, now, act.end) === 1}
              onchange={(event) => change(act, event.currentTarget.checked ? 1 : -1)}>
            <label for={'tracker-' + act.id}>{act.name}</label>
          </div>
          {#if act.detail}<p>{act.detail}</p>{/if}
          {#if partial?.end === act.end && partial.end > now}
            <p>Progression relevée · {number.format(partial.current)} / {number.format(partial.required)}</p>
          {/if}
          <p>{remaining(act.end, now)}
            {#if act.points != null} · {number.format(act.points)} points{/if}</p>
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
{/if}
{#if isVisible('section:alerts')}
  <section class="world-tracker" aria-labelledby="tracker-alerts">
    <h2 id="tracker-alerts">Alertes</h2>
    <ul class="tracker-list">
      {#each visibleAlerts as alert (alert.id)}
        <li>
          <div class="tracker-control">
            <input id={'tracker-' + alert.id} type="checkbox"
              checked={progressAt(tracker.progress, alert, now, alert.end) === 1}
              onchange={(event) => change(alert, event.currentTarget.checked ? 1 : -1)}>
            <label for={'tracker-' + alert.id}>{alert.name}</label>
          </div>
          {#if alert.rewards?.length}<p>{alert.rewards.join(' · ')}</p>{/if}
          <p>
            {#if alert.minLevel != null && alert.maxLevel != null}
              Niveau {alert.minLevel === alert.maxLevel ? alert.minLevel : alert.minLevel + '–' + alert.maxLevel} ·
            {/if}
            {remaining(alert.end, now)}
          </p>
        </li>
      {:else}
        <li>{alerts.length ? 'Aucune alerte ne correspond aux filtres.' : 'Aucune alerte active dans le relevé disponible.'}</li>
      {/each}
    </ul>
  </section>
{/if}
{/if}

<style>
  .week-overview { margin-block: 1.25rem 1.5rem; }
  .week-overview h2 { margin: 0; }
  .week-overview p { margin-block: .35rem 0; }
  .week-tasks { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 10rem), 1fr)); gap: .6rem; padding: 0; list-style: none; }
  .week-tasks button { inline-size: 100%; block-size: 100%; padding: .65rem .75rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; text-align: start; font-weight: normal; }
  .week-tasks button:hover { border-color: var(--accent); }
  .week-tasks .completed { color: var(--success, #a5d296); }
  .week-tasks span { display: block; margin-block-start: .25rem; }
  .world-tracker { margin-block: 1.25rem; }
  .tracker-form { margin-block-start: 1.25rem; }
  .tracker-fields { display: flex; flex-wrap: wrap; align-items: end; gap: .55rem; }
  .tracker-fields > div { display: grid; gap: .2rem; }
  .tracker-fields input[type='number'] { inline-size: 7rem; }
  .tracker-customize { margin-block: .8rem 1rem; }
  .tracker-customize .tracker-fields { align-items: start; margin-block-start: .55rem; }
  .tracker-customize button { margin-block-start: .5rem; }
  .tracker-customize fieldset { border: 1px solid var(--border); border-radius: .4rem; margin: 0; }
  .tracker-custom-row { display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; margin-block: .35rem; }
  .tracker-custom-row input[type='number'] { inline-size: 4.5rem; }
  .tracker-field-label { position: absolute; clip-path: inset(50%); inline-size: 1px; block-size: 1px; overflow: hidden; white-space: nowrap; }
  .tracker-remove { margin-inline-start: auto; }
  .tracker-list { list-style: none; padding: 0; display: grid; gap: .45rem; }
  .tracker-list > li { background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; padding: .6rem .8rem; }
  .tracker-control, .tracker-counter { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
  .tracker-control { min-block-size: 2rem; }
  .tracker-control input { margin: 0; accent-color: var(--accent); }
  .tracker-counter button { padding: .2rem .55rem; }
  summary { cursor: pointer; }
</style>
