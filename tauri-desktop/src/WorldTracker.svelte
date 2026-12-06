<script>
  import { addTask, MAX_TASK_NAME, MAX_TASK_TARGET, MAX_TASKS, nightwaveTasks, periodEnd, progressAt,
    removeTask, restoreTracker, updateProgress } from './worldTracker.js';
  import { remaining } from './worldDisplay.js';

  let { activities, circuitSteel, now } = $props();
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
  ];
  const builtInIds = groups.flatMap(group => group.tasks.map(task => task.id));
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
    return activities?.resets.find(row => row.id === id);
  }

  function details(id) {
    if (id === 'circuitNormal') return activities?.circuitNormal?.join(' · ');
    if (id === 'circuitSteel') return circuitSteel?.join(' · ');
    if (id === 'netracells') return 'Impulsions de recherche partagées avec les deux Archimédées.';
  }

  function change(task, delta) {
    const currentTime = Date.now();
    const progress = updateProgress(tracker.progress, task, currentTime, task.end ?? liveData(task.id)?.end, delta);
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

<p>Progression cochée manuellement, enregistrée sur cet appareil.</p>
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
    <p>Réinitialisation UTC dans {remaining(periodEnd(group.period, now), now)}</p>
    <ul class="tracker-list">
      {#each [...group.tasks, ...tracker.tasks.filter(task => task.period === group.period)] as row (row.id)}
        {@const live = liveData(row.id)}
        {@const end = periodEnd(row.period, now, live?.end)}
        {@const current = progressAt(tracker.progress, row, now, live?.end)}
        <li>
          <div class="tracker-control">
            {#if row.target === 1}
              <input id={'tracker-' + row.id} type="checkbox" checked={current === 1}
                disabled={current === null} onchange={(event) => change(row, event.currentTarget.checked ? 1 : -1)}>
              <label for={'tracker-' + row.id}>{row.name}</label>
            {:else}
              <span>{row.name}</span>
              <div class="tracker-counter" role="group" aria-label={row.name}>
                <button type="button" aria-label={'Diminuer · ' + row.name} onclick={() => change(row, -1)} disabled={!current}>−</button>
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
  </section>
{/each}

<section class="world-tracker" aria-labelledby="tracker-nightwave">
  <h2 id="tracker-nightwave">Ondes nocturnes</h2>
  {#if acts.length}
    <p role="status">{number.format(actPoints)} points dans les défis cochés
      {#if activities?.nightwaveSeason?.number != null} · Saison {activities.nightwaveSeason.number}{/if}</p>
    <ul class="tracker-list">
      {#each acts as act (act.id)}
        <li>
          <div class="tracker-control">
            <input id={'tracker-' + act.id} type="checkbox"
              checked={progressAt(tracker.progress, act, now, act.end) === 1}
              onchange={(event) => change(act, event.currentTarget.checked ? 1 : -1)}>
            <label for={'tracker-' + act.id}>{act.name}</label>
          </div>
          {#if act.detail}<p>{act.detail}</p>{/if}
          <p>{act.daily ? 'Quotidien' : act.elite ? 'Hebdomadaire élite' : 'Hebdomadaire'} · {remaining(act.end, now)}
            {#if act.points != null} · {number.format(act.points)} points{/if}</p>
        </li>
      {/each}
    </ul>
  {:else}
    <p>Aucun défi actif dans le relevé disponible.</p>
  {/if}
</section>

<style>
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
