<script>
  import { addTask, evidenceAt, MAX_TASK_NAME, MAX_TASK_TARGET, MAX_TASKS, nightwaveTasks, periodEnd, progressAt,
    removeTask, restoreTracker, updateProgress } from './worldTracker.js';
  import { remaining } from './worldDisplay.js';
  import AdversaryVendors from './AdversaryVendors.svelte';

  let { activities, circuitSteel, now, evidence, evidenceWarning, nightwaveProgress, nightwaveWarning, rotations, openTracker = undefined } = $props();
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
      task('steel', 'Offre hebdomadaire de Teshin', 'live'),
    ] },
    { name: 'Vendeurs', tasks: [
      task('coda', 'Armes Coda', 'live'), task('tenet', 'Armes Principe', 'live'),
    ] },
  ];
  const builtInIds = groups.flatMap(group => group.tasks.map(task => task.id));
  const weekIds = ['archonHunt', 'circuitNormal', 'circuitSteel', 'netracells', 'steel'];
  const weekTasks = weekIds.map(id => groups[1].tasks.find(task => task.id === id));
  let tracker = $state.raw(load());
  let storageWarning = $state('');
  let formMessage = $state('');
  let nameInput = $state(null);
  const acts = $derived(nightwaveTasks(activities?.nightwave, now));
  const actPoints = $derived(acts.reduce((sum, act) =>
    sum + (progressAt(tracker.progress, act, now, act.end) === 1 ? act.points ?? 0 : 0), 0));
  const number = new Intl.NumberFormat('fr-FR');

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

  function liveData(id) {
    if (id === 'steel') return activities?.steel;
    if (id === 'coda' || id === 'tenet') return rotations?.[id] ?? activities?.vendors?.adversary?.[id];
    return activities?.resets.find(row => row.id === id);
  }

  function details(id) {
    if (id === 'circuitNormal') return activities?.circuitNormal?.join(' · ');
    if (id === 'circuitSteel') return circuitSteel?.join(' · ');
    if (id === 'netracells') return 'Impulsions de recherche partagées avec les deux Archimédées.';
  }

  function change(task, delta) {
    const currentTime = Date.now();
    const end = task.end ?? liveData(task.id)?.end;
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
    save(removeTask(tracker, row.id));
    formMessage = 'Tâche retirée · ' + row.name;
    nameInput?.focus();
  }
</script>

{#if openTracker}
  <section class="week-overview" aria-labelledby="week-overview-title">
    <header>
      <div>
        <h2 id="week-overview-title">Cette semaine</h2>
        <p>Réinitialisation quotidienne dans {remaining(periodEnd('daily', now), now)} · Hebdomadaire dans {remaining(periodEnd('weekly', now), now)}</p>
      </div>
      <button type="button" onclick={openTracker}>Ouvrir le suivi</button>
    </header>
    <ul class="week-tasks">
      {#each weekTasks as row (row.id)}
        {@const live = liveData(row.id)}
        {@const end = periodEnd(row.period, now, live?.end)}
        {@const manual = progressAt(tracker.progress, row, now, live?.end)}
        {@const automatic = evidenceAt(evidence, row, now, live?.end)}
        {@const current = manual === null ? null : Math.max(manual, automatic?.count ?? 0)}
        <li>
          <strong>{row.name}</strong>
          <span>{current === null ? 'Progression indisponible' : current + ' / ' + row.target}</span>
          {#if automatic?.detail}<p>{automatic.detail}</p>{/if}
          {#if live?.boss || (row.id === 'steel' && live?.name) || details(row.id)}
            <p>{live?.boss ?? (row.id === 'steel' ? live?.name : details(row.id))}</p>
          {/if}
          <p>{end === null ? 'Rotation indisponible' : remaining(end, now)}</p>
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
{#each groups as group (group.name)}
  <section class="world-tracker" aria-label={group.name}>
    <h2>{group.name}</h2>
    {#if group.period}<p>Réinitialisation UTC dans {remaining(periodEnd(group.period, now), now)}</p>{/if}
    <ul class="tracker-list">
      {#each [...group.tasks, ...tracker.tasks.filter(task => task.period === group.period)] as row (row.id)}
        {@const live = liveData(row.id)}
        {@const end = periodEnd(row.period, now, live?.end)}
        {@const manual = progressAt(tracker.progress, row, now, live?.end)}
        {@const automatic = evidenceAt(evidence, row, now, live?.end)}
        {@const current = manual === null ? null : Math.max(manual, automatic?.count ?? 0)}
        <li>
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
          </div>
          {#if details(row.id)}<p>{details(row.id)}</p>{/if}
          {#if automatic?.detail}<p>{automatic.detail}</p>{/if}
          {#if row.period === 'live'}
            {#if end === null}
              <p>Rotation indisponible · actualise le relevé.</p>
            {:else}
              <p>{live?.boss ?? (row.id === 'steel' ? live?.name : '')}{live?.boss || row.id === 'steel' ? ' · ' : ''}{remaining(end, now)}</p>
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
      {/each}
    </ul>
    {#if !group.period}
      <details>
        <summary>Voir les armes et les bonus des vendeurs</summary>
        <AdversaryVendors {rotations} {now} />
      </details>
    {/if}
  </section>
{/each}

<section class="world-tracker" aria-labelledby="tracker-nightwave">
  <h2 id="tracker-nightwave">Ondes nocturnes</h2>
  {#if nightwaveProgress?.end > now && nightwaveProgress.end === activities?.nightwaveSeason?.end && nightwaveProgress.standing != null}
    <p>{number.format(nightwaveProgress.standing)} points de réputation relevés dans l’inventaire</p>
  {/if}
  {#if nightwaveWarning}<p role="status">{nightwaveWarning}</p>{/if}
  {#if acts.length}
    <p role="status">{number.format(actPoints)} points dans les défis cochés
      {#if activities?.nightwaveSeason?.number != null} · Saison {activities.nightwaveSeason.number}{/if}</p>
    <ul class="tracker-list">
      {#each acts as act (act.id)}
        {@const partial = nightwaveProgress?.acts[act.id]}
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
          <p>{act.daily ? 'Quotidien' : act.elite ? 'Hebdomadaire élite' : 'Hebdomadaire'} · {remaining(act.end, now)}
            {#if act.points != null} · {number.format(act.points)} points{/if}</p>
        </li>
      {/each}
    </ul>
  {:else}
    <p>Aucun défi actif dans le relevé disponible.</p>
  {/if}
</section>
{/if}

<style>
  .week-overview { margin-block: 1.25rem 1.5rem; }
  .week-overview h2 { margin: 0; }
  .week-overview p { margin-block: .35rem 0; }
  .week-tasks { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 10rem), 1fr)); gap: .6rem; padding: 0; list-style: none; }
  .week-tasks li { padding: .65rem .75rem; background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; }
  .week-tasks span { display: block; margin-block-start: .25rem; }
  .world-tracker { margin-block: 1.25rem; }
  .tracker-form { margin-block-start: 1.25rem; }
  .tracker-fields { display: flex; flex-wrap: wrap; align-items: end; gap: .55rem; }
  .tracker-fields > div { display: grid; gap: .2rem; }
  .tracker-fields input[type='number'] { inline-size: 7rem; }
  .tracker-remove { margin-inline-start: auto; }
  .tracker-list { list-style: none; padding: 0; display: grid; gap: .45rem; }
  .tracker-list > li { background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; padding: .6rem .8rem; }
  .tracker-control, .tracker-counter { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; }
  .tracker-control { min-block-size: 2rem; }
  .tracker-control input { margin: 0; accent-color: var(--accent); }
  .tracker-counter button { padding: .2rem .55rem; }
  summary { cursor: pointer; }
</style>
