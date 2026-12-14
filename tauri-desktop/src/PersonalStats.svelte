<script>
  import { choice, readView, saveView } from './viewPreferences.js';
  import { PROFILE_CAREER_KEYS as fields } from '../../config/shared/personalProfile.ts';
  import { fallbackNameFromUniqueName } from '../../config/shared/displayName.ts';

  let { profile, names, children } = $props();
  const tabs = {
    career: 'Carrière', equipment: 'Équipement', enemies: 'Ennemis',
    abilities: 'Pouvoirs', missions: 'Missions', appearance: 'Configurations',
  };
  const labels = {
    TimePlayedSec: 'Temps de jeu', Income: 'Crédits gagnés', ReviveCount: 'Réanimations',
    HealCount: 'Soins', Deaths: 'Morts', MeleeKills: 'Éliminations en mêlée',
    MissionsCompleted: 'Missions terminées', MissionsFailed: 'Missions échouées',
    MissionsQuit: 'Missions quittées', MissionsInterrupted: 'Missions interrompues',
    MissionsDumped: 'Missions abandonnées', CiphersSolved: 'Piratages réussis',
    CiphersFailed: 'Piratages échoués', CipherTime: 'Temps de piratage',
    PickupCount: 'Objets ramassés', DestroyCount: 'Objets détruits', FishCount: 'Poissons pêchés',
    name: 'Nom', equipTime: 'Temps équipé', kills: 'Éliminations', headshots: 'Tirs à la tête',
    assists: 'Assistances', xp: 'Affinité', finishers: 'Coups de grâce', deaths: 'Morts',
    scans: 'Scans', used: 'Utilisations', highScore: 'Meilleur score',
  };
  const metrics = {
    equipment: ['equipTime','kills','headshots','assists','xp'],
    enemies: ['kills','headshots','assists','finishers','deaths','scans'],
    abilities: ['used'], missions: ['highScore'],
  };
  const totalFields = ['TimePlayedSec','MissionsCompleted','Income','ReviveCount'];
  const numbers = new Intl.NumberFormat('fr-FR', { maximumFractionDigits: 1 });
  const collator = new Intl.Collator('fr', { numeric: true, sensitivity: 'base' });
  const pageSize = 50;
  const saved = readView('personal');
  const initial = choice(saved.section, Object.keys(tabs));
  let section = $state(initial);
  let query = $state('');
  let sort = $state(choice(saved.sort, ['name', ...(metrics[initial] ?? [])]));
  let desc = $state(saved.desc === true);
  $effect(() => saveView('personal', { section, sort, desc }));
  let page = $state(0);
  const rows = $derived.by(() => {
    if (!profile || !metrics[section]) return [];
    const key = query.trim().toLocaleLowerCase('fr');
    return (profile[section] ?? []).map(row => ({
      ...row, name: names[row.type] || fallbackNameFromUniqueName(row.type),
    })).filter(row => row.name.toLocaleLowerCase('fr').includes(key)).sort((a,b) => {
      if (a[sort] == null || b[sort] == null) {
        if (a[sort] == null && b[sort] == null) return collator.compare(a.name, b.name);
        return a[sort] == null ? 1 : -1;
      }
      const delta = sort === 'name' ? collator.compare(a.name,b.name) : a[sort] - b[sort];
      return delta * (desc ? -1 : 1) || collator.compare(a.name,b.name);
    });
  });
  const pages = $derived(Math.max(1, Math.ceil(rows.length / pageSize)));
  const current = $derived(Math.min(page, pages - 1));
  function display(field, value) {
    if (value == null) return 'Non renseigné';
    if (field === 'TimePlayedSec' || field === 'equipTime') return numbers.format(value / 3600) + ' h';
    return numbers.format(value) + (field === 'CipherTime' ? ' s' : '');
  }
  function select(key) {
    section = key;
    query = '';
    sort = 'name';
    desc = false;
    page = 0;
  }
</script>

{#if profile}
  <div class="summary panel" data-summary-strip="grid">
    {#each totalFields as field}
      <div><small>{labels[field]}</small><strong>{display(field, profile.career[field])}</strong></div>
    {/each}
  </div>
  <div class="sections" role="group" aria-label="Statistiques personnelles" data-profile-sections>
    {#each Object.entries(tabs) as [key,label]}
      <button data-profile-section={key} aria-pressed={section === key} onclick={() => select(key)}>{label}</button>
    {/each}
  </div>
  {#if section === 'career'}
    <div class="panel career">
      {#each fields as field}
        <div data-profile-career={field}><span>{labels[field]}</span>{display(field, profile.career[field])}</div>
      {/each}
      {#if profile.career.CipherTime != null && profile.career.CiphersSolved > 0}
        <div><span>Durée moyenne d’un piratage</span>{display('CipherTime', profile.career.CipherTime / profile.career.CiphersSolved)}</div>
      {/if}
    </div>
  {:else if section === 'appearance'}
    {@render children()}
  {:else}
    <div class="panel stats-table">
      <div class="toolbar">
        <input type="search" aria-label="Rechercher dans {tabs[section]}" placeholder="Rechercher…" bind:value={query} oninput={() => page = 0} />
        {#if profile[section]}<span>{numbers.format(rows.length)} résultat{rows.length > 1 ? 's' : ''}</span>{/if}
      </div>
      {#if !profile[section]}<p>Aucune donnée fournie par le profil pour cette catégorie.</p>
      {:else if !rows.length}<p>{query ? 'Aucun résultat.' : 'Aucune entrée enregistrée.'}</p>
      {:else}
        <div class="scroll">
          <table>
            <thead><tr>
              {#each ['name', ...metrics[section]] as field}
                <th scope="col" aria-sort={sort === field ? (desc ? 'descending' : 'ascending') : 'none'}>
                  <button onclick={() => { desc = sort === field ? !desc : field !== 'name'; sort = field; page = 0; }}>
                    {labels[field]}{sort === field ? desc ? ' ↓' : ' ↑' : ''}
                  </button>
                </th>
              {/each}
            </tr></thead>
            <tbody>
              {#each rows.slice(current * pageSize, (current + 1) * pageSize) as row (row.type)}
                <tr><th scope="row">{row.name}</th>
                  {#each metrics[section] as field}<td>{display(field, row[field])}</td>{/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        {#if pages > 1}
          <div class="pagination">
            <button disabled={!current} onclick={() => page = current - 1}>Précédent</button>
            {current + 1} / {pages}
            <button disabled={current + 1 >= pages} onclick={() => page = current + 1}>Suivant</button>
          </div>
        {/if}
      {/if}
    </div>
  {/if}
{:else}
  {@render children()}
{/if}

<style>
  .panel { background: var(--panel); border: 1px solid var(--border); border-radius: .75rem; min-width: 0; }
  .summary { display: grid; grid-template-columns: repeat(auto-fit,minmax(min(100%,12rem),1fr)); padding: 0; gap: 1rem 0; overflow: hidden; padding-block: 1rem; }
  .summary div { position: relative; display: grid; gap: .4rem; text-align: center; padding-inline: 1rem; }
  .summary div::before { content: ''; position: absolute; background: var(--border); }
  .summary div::before { left: -1px; top: 0; bottom: 0; width: 1px; }
  .summary small { text-transform: uppercase; font-weight: 600; font-size: .8rem; }
  small, .career span, .toolbar span, .stats-table p { color: var(--muted); font-size: max(.875rem,14px); }
  strong { font: 700 1.65rem/1.15 var(--electron-display); }
  .sections, .toolbar, .pagination { display: flex; gap: .4rem; align-items: center; flex-wrap: wrap; }
  .sections { margin-block: 1rem; }
  .sections button { font-size: var(--type-small); padding: .3rem .7rem; color: var(--muted); background: color-mix(in srgb, var(--panel) 90%, var(--muted)); border: 1px solid transparent; min-height: 36px; }
  .sections button:hover { border-color: var(--border); }
  .sections button[aria-pressed=true] { border-color: var(--accent); color: var(--accent); background: color-mix(in srgb,var(--accent) 15%, transparent); }
  .career { display: grid; gap: 0 2rem; grid-template-columns: repeat(2, minmax(0, 1fr)); padding: .5rem 1.25rem; }
  @container (max-width: 36rem) { .career { grid-template-columns: minmax(0,1fr); } }
  .career div { text-align: right; overflow-wrap: anywhere; display: flex; justify-content: space-between; align-items: center; gap: 1rem; padding-block: .75rem; border-bottom: 1px solid var(--border); font-variant-numeric: tabular-nums; }
  .career span { text-align: left; }
  .stats-table { padding: .75rem; }
  .toolbar { justify-content: space-between; margin-bottom: .75rem; }
  .toolbar input { width: min(100%,20rem); }
  .scroll { overflow-x: auto; }
  table { width: 100%; }
  td, th { text-align: right; white-space: nowrap; padding: .5rem; font-variant-numeric: tabular-nums; }
  th:first-child { text-align: left; }
  th button { background: transparent; border: none; padding: 0; color: var(--muted); }
  .pagination { justify-content: end; margin-top: .75rem; }
</style>
