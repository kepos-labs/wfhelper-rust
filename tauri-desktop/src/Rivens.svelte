<script module>
  import { invoke } from '@tauri-apps/api/core';

  let previewRequest = Promise.resolve();
  function setNativePreview(payload, comparison = null) {
    const request = previewRequest.then(() => invoke('overlay_riven_preview', { payload, comparison }));
    previewRequest = request.catch(() => {});
    return request;
  }
</script>

<script>
  import { onDestroy, onMount, tick } from 'svelte';
  import { choice, readView, saveView } from './viewPreferences.js';
  import { grades, rivenPreferences } from './rivenPreferences.js';
  import { scoreRivenOffers, filterRivenOffers, gradeFamilies, matchesRivenGrades, validBounds } from './rivenFilters.js';
  import { describeRivenChallenge, groupVeiledRivens } from './rivenChallenge.js';
  import cardTemplate from '../../assets/RivenTemplate.webp?no-inline';

  const tabs = [['unveiled', 'Dévoilés'], ['veiled', 'Voilés'], ['finder', 'Recherche de Rivens'], ['all', 'Tous']];
  const number = new Intl.NumberFormat('fr-FR');
  const signed = new Intl.NumberFormat('fr-FR', { signDisplay: 'exceptZero', maximumFractionDigits: 2 });
  const collator = new Intl.Collator('fr-FR', { numeric: true, sensitivity: 'base' });
  const fold = (text) => text.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLowerCase();
  let snapshot = $state.raw(null);
  let busy = $state(false);
  let warning = $state('');
  const viewKey = 'wfhelper.rivens.view';
  const sizeKey = 'wfhelper.rivens.card-size';
  function readPreference(key) {
    try { return localStorage.getItem(key); } catch { return null; }
  }
  function savePreference(key, value) {
    try { localStorage.setItem(key, value); } catch {}
  }
  const savedTab = readPreference(viewKey);
  const initialTab = choice(savedTab, tabs.map(([key]) => key));
  const filtersFor = view => rivenPreferences(view, readView('rivens-' + view));
  let tab = $state(initialTab);
  let cardSize = $state(readPreference(sizeKey) === 'compact' ? 'compact' : 'full');
  let query = $state('');
  let { category, sort, statSign, grade, attributeGrade } = $state(filtersFor(initialTab));
  $effect(() => {
    if (tab !== 'finder') saveView('rivens-' + tab, { category, sort, statSign, grade, attributeGrade });
  });
  let selected = $state.raw(null);
  let detail = $state(null);
  let detailTrigger;
  let previewRank = $state(null);
  const nativePreview = navigator.userAgent.includes('Windows');
  let overlayRow = $state.raw(null);
  let overlayCandidate = $state.raw(null);
  let candidateIndex = $state(-1);
  const candidates = $derived(selected?.weapon ? (snapshot?.rows ?? []).filter((row) =>
    row !== selected && row.filter === 'unveiled' && row.weapon === selected.weapon && row.attributes.length
  ) : []);
  const candidate = $derived(candidates[candidateIndex] ?? null);
  let overlayBusy = $state(false);
  let overlayError = $state('');
  let overlayGeneration = 0;
  const challenge = $derived(selected?.challenge ? describeRivenChallenge(selected.challenge) : null);
  const canPreviewRanks = $derived(selected?.attributes.some(attribute => attribute.rank_values));
  let offers = $state.raw(null);
  let offerLimit = $state(20);
  let offerBusy = $state(false);
  let offerError = $state('');
  let offerFilters = $state({
    kind: '', priceMin: undefined, priceMax: undefined, rerollsMin: undefined, rerollsMax: undefined,
    activeOnly: false, hideOne: false,
  });
  const sellerStatus = { online: 'En ligne', ingame: 'En jeu', offline: 'Hors ligne' };
  let matchStats = $state(false);
  let offerGeneration = 0;
  const rows = $derived((snapshot?.rows ?? []).filter((row) => tab === 'all' || row.filter === tab));
  const categories = $derived([...new Set(rows.map((row) => row.category))].sort());
  const shown = $derived(rows.filter((row) =>
    (!category || row.category === category) &&
    (!statSign || row.attributes.some((attribute) => attribute.positive === (statSign === 'bonus'))) &&
    matchesRivenGrades(row, grade, attributeGrade) &&
    fold([rivenTitle(row), row.category, row.state, ...row.attributes.flatMap((attribute) => [attribute.label, attribute.tag])].join(' ')).includes(fold(query.trim()))
  ).sort((a, b) => sort === 'rerolls'
    ? (b.rerolls ?? -1) - (a.rerolls ?? -1) || collator.compare(a.name, b.name)
    : sort === 'grade'
      ? gradeOrder(a.grade) - gradeOrder(b.grade) || collator.compare(a.name, b.name)
      : collator.compare(a.name, b.name)));
  const total = $derived(shown.reduce((sum, row) => sum + BigInt(row.quantity), 0n));
  const unveiled = $derived(shown.filter((row) => row.filter === 'unveiled'));
  const veiledGroups = $derived(groupVeiledRivens(shown));
  const rivenTitle = row => row.generated_name ? row.name + ' ' + row.generated_name : row.name;
  const unseen = $derived(shown.filter(row => row.filter === 'veiled' && row.state === 'Pile voilée'));
  const unknown = $derived(shown.filter(row => row.filter === 'unknown'));
  let catalog = $state.raw(null);
  let catalogError = $state('');
  let weaponText = $state('');
  let weapon = $state(null);
  let slots = $state([true,true,true,false].map(positive => ({ positive, key: '', required: false })));
  const finder = readView('rivens-finder');
  let requireNegative = $state(finder.requireNegative === true);
  let threshold = $state(Number.isFinite(finder.threshold) && finder.threshold >= 0 && finder.threshold <= 100
    ? finder.threshold : 0);
  $effect(() => {
    if (tab === 'finder' && Number.isFinite(threshold) && threshold >= 0 && threshold <= 100) {
      saveView('rivens-finder', { threshold, requireNegative });
    }
  });
  const choices = $derived((catalog?.weapons ?? []).filter(entry =>
    fold(entry.name + ' ' + entry.slug).includes(fold(weaponText.trim()))).slice(0, 50));
  const filteredOffers = $derived(filterRivenOffers(offers?.rows ?? [], offerFilters));
  const shownOffers = $derived(tab === 'finder'
    ? scoreRivenOffers(filteredOffers, slots, requireNegative, threshold) : filteredOffers);
  async function loadCatalog() {
    catalogError = '';
    try {
      const data = await invoke('riven_finder_catalog');
      catalog = { weapons: data.weapons.sort((a,b) => collator.compare(a.name,b.name)),
        stats: Object.entries(data.stats).sort((a,b) => collator.compare(a[1],b[1])) };
    } catch (reason) { catalogError = String(reason); }
  }
  function chooseWeapon(entry) {
    weapon = entry;
    if (entry) weaponText = entry.name;
    select(null);
  }
  const invalidPrices = $derived(!validBounds(offerFilters.priceMin, offerFilters.priceMax));
  const invalidRerolls = $derived(!validBounds(offerFilters.rerollsMin, offerFilters.rerollsMax));
  const comparable = $derived(selected?.attributes.filter((attribute) => attribute.market_key) ?? []);

  function gradeOrder(grade) {
    const index = grades.indexOf(grade);
    return index < 0 ? 99 : index;
  }

  function select(row) {
    selected = row;
    previewRank = null;
    candidateIndex = -1;
    offerGeneration += 1;
    offers = null;
    offerError = '';
    offerBusy = false;
    matchStats = false;
  }

  async function openRiven(row, event) {
    detailTrigger = event.currentTarget;
    select(row);
    await tick();
    if (selected === row && detail && !detail.open) detail.showModal();
  }

  function closeRiven() {
    select(null);
    dismissStaleOverlay();
    detailTrigger?.focus();
    detailTrigger = null;
  }

  function setTab(value) {
    if (tab !== value) query = '';
    if (value === 'finder' && !catalog) loadCatalog();
    if (value === 'finder') offerFilters.activeOnly = true;
    tab = value;
    ({ category, sort, statSign, grade, attributeGrade } = filtersFor(value));
    if (snapshot && !categories.includes(category)) category = '';
    savePreference(viewKey, value);
    select(null);
  }

  async function compareOffers() {
    const gameRef = tab === 'finder' ? weapon?.id : selected?.weapon;
    if (!gameRef || offerBusy) return;
    const generation = ++offerGeneration;
    offerBusy = true;
    offerError = '';
    offers = null;
    offerLimit = 20;
    try {
      const marketKeys = (positive) => matchStats ? [...new Set(comparable
        .filter((attribute) => attribute.positive === positive)
        .map((attribute) => attribute.market_key))] : [];
      const result = await invoke('riven_market_offers', {
        gameRef, positiveStats: marketKeys(true), negativeStats: marketKeys(false),
      });
      if (generation === offerGeneration) offers = result;
    } catch (reason) {
      if (generation === offerGeneration) offerError = String(reason);
    } finally {
      if (generation === offerGeneration) offerBusy = false;
    }
  }

  function displayValue(attribute, value = attribute.value) {
    if (value == null) return '—';
    if (attribute.unit === 'multiplier') return '×' + number.format(value);
    return signed.format(value) + (attribute.unit === 'percent' ? ' %' : '');
  }

  function overlayPayload(row) {
    return row && {
      name: row.name, rank: row.rank, rerolls: row.rerolls, grade: row.grade,
      attributes: row.attributes.map((attribute) => ({
        label: attribute.label, positive: attribute.positive, grade: attribute.grade,
        value: attribute.value == null ? null : displayValue(attribute),
      })),
    };
  }

  async function toggleOverlay() {
    const previous = overlayRow;
    const previousCandidate = overlayCandidate;
    const row = previous ? null : selected;
    const compareTo = row ? candidate : null;
    const generation = ++overlayGeneration;
    overlayRow = row;
    overlayCandidate = compareTo;
    overlayBusy = true;
    overlayError = '';
    try {
      await setNativePreview(overlayPayload(row), overlayPayload(compareTo));
    } catch (reason) {
      if (generation === overlayGeneration) {
        overlayRow = previous;
        overlayCandidate = previousCandidate;
        overlayError = String(reason);
      }
    } finally {
      if (generation === overlayGeneration) overlayBusy = false;
    }
  }

  function dismissStaleOverlay() {
    if (!overlayRow) return;
    ++overlayGeneration;
    overlayRow = null;
    overlayCandidate = null;
    overlayBusy = false;
    void setNativePreview(null).catch(() => {});
  }

  async function refresh(loadValues = false) {
    if (busy) return;
    busy = true;
    try {
      const keepId = selected?.id;
      snapshot = await invoke('riven_snapshot', { loadValues });
      if (tab !== 'finder') select(keepId ? snapshot.rows.find((row) => row.id === keepId) ?? null : null);
      if (!selected && detail?.open) detail.close();
      if (!categories.includes(category)) category = '';
      warning = snapshot.warning ?? '';
    } catch (reason) {
      warning = String(reason);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (tab === 'finder') { offerFilters.activeOnly = true; loadCatalog(); }
    refresh();
  });
  onDestroy(dismissStaleOverlay);
  $effect(() => {
    if (overlayRow && (overlayRow !== selected || overlayCandidate !== candidate || !shown.includes(selected))) {
      dismissStaleOverlay();
    }
  });
</script>

<header>
  <div>
    <h1>Rivens</h1>
    <p>{snapshot?.source ? new Date(snapshot.source * 1000).toLocaleString('fr-FR') : 'Inventaire indisponible'}</p>
  </div>
  {#if tab !== 'finder'}<button onclick={() => refresh()} disabled={busy}>Actualiser</button>{/if}
</header>

<div class="eras" role="group" aria-label="État des Rivens">
  {#each tabs as [value, label] (value)}
    <button type="button" aria-pressed={tab === value} onclick={() => setTab(value)}>{label}</button>
  {/each}
</div>
{#if tab === 'finder'}
  {#if catalogError}
    <p role="alert">{catalogError}</p><button onclick={loadCatalog}>Réessayer</button>
  {:else if !catalog}
    <p role="status">Chargement du catalogue de warframe.market…</p>
  {:else}
    <section class="finder" aria-label="Recherche de Rivens">
      <div>
        <h2>Arme</h2>
        <input type="search" aria-label="Rechercher une arme" bind:value={weaponText}
          oninput={() => chooseWeapon(null)} placeholder="Rechercher une arme…" />
        {#if !weapon && weaponText.trim()}
          <div class="choices">
            {#each choices as entry}
              <button onclick={() => chooseWeapon(entry)}>{entry.name}</button>
            {:else}<p>Aucune arme trouvée.</p>{/each}
          </div>
        {/if}
      </div>
      <div>
        <h2>Attributs</h2>
        {#each slots as slot, index}
          <div class="slot">
            <strong>{slot.positive ? '+' : '−'}</strong>
            <select aria-label={slot.positive ? 'Bonus ' + (index + 1) : 'Malus'} bind:value={slot.key}>
              <option value="">{slot.positive ? 'Bonus au choix' : 'Malus au choix'}</option>
              {#each catalog.stats as [key, label]}
                <option value={key} disabled={slots.some((other,i) => i !== index && other.key === key)}>{label}</option>
              {/each}
            </select>
            <label><input type="checkbox" bind:checked={slot.required} disabled={!slot.key} /> Requis</label>
          </div>
        {/each}
      </div>
      <div>
        <h2>Filtres</h2>
        <label>Similarité minimale (%) <input type="number" min="0" max="100" bind:value={threshold} /></label>
        <label class="offer-option"><input type="checkbox" bind:checked={requireNegative} /> Malus obligatoire</label>
        <button disabled={!weapon || offerBusy || threshold < 0 || threshold > 100} onclick={compareOffers}>Rechercher sur warframe.market</button>
      </div>
    </section>
    {#if offerBusy}<p role="status">Recherche en cours…</p>{/if}
    {#if offerError}<p role="alert">{offerError}</p>{/if}
    {@render offerResults()}
  {/if}
{:else}
<div class="filters riven-filters">
  <label class="search">Recherche<input type="search" bind:value={query} placeholder="Arme ou attribut" /></label>
  <label>Catégorie<select bind:value={category}>
    <option value="">Toutes</option>
    {#each categories as value (value)}<option {value}>{value}</option>{/each}
  </select></label>
  <label>Ordre<select bind:value={sort}><option value="name">Nom</option><option value="grade">Qualité du jet</option><option value="rerolls">Relances</option></select></label>
  {#if tab !== 'veiled'}
    <label>Cartes<select bind:value={cardSize} onchange={() => savePreference(sizeKey, cardSize)}>
      <option value="full">Complètes</option><option value="compact">Compactes</option>
    </select></label>
    <label>Attributs<select bind:value={statSign}><option value="">Tous</option><option value="bonus">Avec bonus</option><option value="malus">Avec malus</option></select></label>
    <div class="filter-field">
      <label for="riven-grade-family">Qualité du jet</label>
      <select id="riven-grade-family" bind:value={grade}>
        <option value="">Toutes</option>
        {#each gradeFamilies as value (value)}<option {value}>{value}</option>{/each}
      </select>
    </div>
    <div class="filter-field">
      <label for="riven-attribute-grade">Qualité d’au moins un attribut</label>
      <select id="riven-attribute-grade" bind:value={attributeGrade}>
        <option value="">Toutes</option>
        {#each grades as value (value)}<option {value}>{value}</option>{/each}
      </select>
    </div>
  {/if}
</div>

{#if warning}<p class="notice" role="alert">{warning}</p>{/if}
{#if snapshot?.values_warning}<p class="notice" role="status">{snapshot.values_warning}</p>{/if}
{#if busy && !snapshot}
  <p role="status">Lecture de l’inventaire…</p>
{:else if snapshot?.source}
  <p class="mode">{number.format(total)} {total === 1n ? 'Riven' : 'Rivens'} · {shown.length} {shown.length === 1 ? 'ligne' : 'lignes'}</p>
  {#if shown.length}
    {#if unveiled.length}
      <div class="riven-grid" data-riven-card-size={cardSize}>
        {#each unveiled as row (row)}
          <article data-riven-card={row.id ?? undefined}>
            <button type="button" class="riven-card" class:full={cardSize === 'full'} aria-haspopup="dialog"
              aria-label={'Détail du Riven · ' + rivenTitle(row)} onclick={(event) => openRiven(row, event)}
              style:--riven-template={'url("' + cardTemplate + '")'}>
              <span class="riven-card-title" title={rivenTitle(row)}>{rivenTitle(row)}</span>
              <span class="riven-card-grade" data-riven-grade>{row.grade ?? '—'}</span>
              {#if row.dissolve_endo != null}<span class="riven-card-endo">{number.format(row.dissolve_endo)} Endo</span>{/if}
              <span class="riven-card-stats">
                {#each row.attributes as attribute}
                  <span class:negative={!attribute.positive}>
                    <strong>{displayValue(attribute)}</strong> {attribute.label}{#if attribute.grade} · {attribute.grade}{/if}
                  </span>
                {/each}
              </span>
              <span class="riven-card-meta">
                <span>MR {row.mastery ?? '—'}</span>
                <span>{row.rerolls == null ? 'Relances inconnues' : number.format(row.rerolls) + ' relance(s)'}</span>
              </span>
              {#if row.rank != null}
                <span class="riven-rank" aria-label={'Rang ' + row.rank + ' sur 8'}>
                  {#each Array(8) as _, rank}<i class:filled={rank < row.rank} aria-hidden="true"></i>{/each}
                </span>
              {/if}
            </button>
          </article>
        {/each}
      </div>
    {/if}
    {#each veiledGroups as { type, label: name, entries: group } (type)}
      <section class="veiled-group" aria-label={'Rivens voilés · ' + name}>
        <h2>{name} <span>×{group.reduce((sum, row) => sum + BigInt(row.quantity), 0n).toLocaleString('fr-FR')}</span></h2>
        {#each group as row (row)}
          {@const task = row.challenge ? describeRivenChallenge(row.challenge) : null}
          <button type="button" class="veiled-row" aria-haspopup="dialog" onclick={(event) => openRiven(row, event)}>
            <strong>{row.name}</strong><span>{task ? [task.goal, task.condition].filter(Boolean).join(' ') : 'Aucun défi assigné'}</span>
            {#if task?.fraction != null}
              <progress max="1" value={task.fraction} aria-label="Progression du défi"></progress>
              <span>{number.format(task.progress)} / {number.format(task.required)}</span>
            {/if}
          </button>
        {/each}
      </section>
    {/each}
    {#if unseen.length || unknown.length}
      <section class="veiled-group" aria-label="Autres Rivens">
        <h2>{unseen.length ? 'Rivens voilés à équiper' : 'Rivens non identifiés'}</h2>
        <div class="unseen-grid">
          {#each [...unseen, ...unknown] as row (row)}
            <button type="button" aria-haspopup="dialog" onclick={(event) => openRiven(row, event)}>
              <strong>{row.name}</strong><span>×{number.format(BigInt(row.quantity))}</span>
              <small>{row.filter === 'veiled' ? 'Équipe le mod pour afficher son défi' : row.state}</small>
            </button>
          {/each}
        </div>
      </section>
    {/if}
  {:else}
    <p class="empty">Aucun Riven pour ces filtres.</p>
  {/if}
{/if}

{/if}
<dialog class="riven-detail" aria-labelledby="selected-riven-name" bind:this={detail} onclose={closeRiven}>
  {#if selected}
    <header>
      <h2 id="selected-riven-name">{rivenTitle(selected)}</h2>
      <form method="dialog"><button type="submit">Fermer</button></form>
    </header>
    <p>{selected.category} · {selected.state}</p>
    <dl>
      <div><dt>Rang du mod</dt><dd>{selected.rank ?? '—'}</dd></div>
      <div><dt>Maîtrise requise</dt><dd>{selected.mastery ?? '—'}</dd></div>
      <div><dt>Endo à la dissolution</dt><dd>{selected.dissolve_endo == null ? 'Inconnu' : number.format(selected.dissolve_endo) + ' (estimation)'}</dd></div>
      <div><dt>Polarité</dt><dd>{selected.polarity ?? '—'}</dd></div>
      {#if selected.disposition != null}<div><dt>Disposition</dt><dd>{number.format(selected.disposition)}</dd></div>{/if}
    </dl>
    {#if selected.attributes.length}
      <h3>Attributs</h3>
      {#if nativePreview && selected.filter === 'unveiled'}
        {#if candidates.length}
          <div class="riven-rank-preview">
            <label for="riven-overlay-candidate">Jet à comparer</label>
            <select id="riven-overlay-candidate" bind:value={candidateIndex}>
              <option value={-1}>Aucun · aperçu du jet seul</option>
              {#each candidates as row, index (row)}
                <option value={index}>Exemplaire {index + 1} · Rang {row.rank ?? 'inconnu'} · {row.grade ?? 'Sans note'} · {row.rerolls ?? '—'} relance(s)</option>
              {/each}
            </select>
          </div>
        {/if}
        <button type="button" aria-pressed={overlayRow === selected}
          onclick={toggleOverlay} disabled={overlayBusy}>{candidate ? 'Comparer les jets en overlay' : 'Aperçu du jet en overlay'}</button>
      {/if}
      {#if overlayError}<p class="notice" role="status">{overlayError}</p>{/if}
      {#if !snapshot?.values_ready}
        <button onclick={() => refresh(true)} disabled={busy}>Charger les valeurs des jets</button>
      {/if}
      {#if canPreviewRanks}
        <div class="riven-rank-preview">
          <label for="riven-preview-rank">Simuler un rang</label>
          <select id="riven-preview-rank" bind:value={previewRank}>
            <option value={null}>Rang actuel</option>
            {#each Array.from({ length: 9 }, (_, rank) => rank) as rank (rank)}
              <option value={rank}>Rang {rank}{rank === 8 ? ' · maximum' : ''}</option>
            {/each}
          </select>
        </div>
      {/if}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (Scrollable table needs a keyboard focus target.) -->
      <div class="inventory-table riven-traits" role="region" aria-label="Valeurs et qualité des attributs" tabindex="0">
        <table>
          <thead><tr><th scope="col">Attribut</th><th scope="col">Valeur actuelle</th>
            {#if previewRank !== null}<th scope="col">Rang {previewRank}</th>{/if}
            <th scope="col">Note du jet</th>
          </tr></thead>
          <tbody>{#each selected.attributes as attribute}
            <tr>
              <th scope="row">{attribute.label}<small>{attribute.positive ? 'Bonus' : 'Malus'}</small></th>
              <td>{displayValue(attribute)}</td>
              {#if previewRank !== null}<td>{displayValue(attribute, attribute.rank_values?.[previewRank] ?? null)}</td>{/if}
              <td>{attribute.grade ?? '—'}</td>
            </tr>
          {/each}</tbody>
        </table>
      </div>
    {/if}
    {#if challenge}
      <h3>Défi</h3>
      <p>{challenge.goal}</p>
      {#if challenge.condition}<p>{challenge.condition}</p>{/if}
      {#if challenge.fraction !== null}
        <label class="riven-progress" for="riven-challenge-progress">
          Progression · {number.format(challenge.progress)} / {number.format(challenge.required)}
          <progress id="riven-challenge-progress" value={challenge.fraction} max="1"></progress>
        </label>
      {:else if challenge.progress !== null}
        <p>Progression relevée · {number.format(challenge.progress)}</p>
      {/if}
    {:else if selected.filter === 'veiled'}
      <h3>Défi</h3>
      <p>Aucun défi assigné dans l’instantané.</p>
    {/if}
    {#if selected.weapon}
      <div class="offer-heading">
        <h3>Offres de la même arme</h3>
        <button onclick={compareOffers} disabled={offerBusy}>Consulter warframe.market</button>
      </div>
      {#if comparable.length}
        <label class="offer-option"><input type="checkbox" bind:checked={matchStats} disabled={offerBusy} onchange={() => { offers = null; offerError = ''; }} /> Rechercher les mêmes bonus et malus ({comparable.length})</label>
      {/if}
      {#if offerBusy}<p role="status">Recherche d’offres publiques…</p>{/if}
      {#if offerError}<p class="notice" role="alert">{offerError}</p>{/if}
      {#if offers}
        {@render offerResults()}
      {/if}
    {/if}
  {/if}
</dialog>

{#snippet offerResults()}
        <fieldset class="offer-filters">
          <legend>Filtres des annonces</legend>
          <div class="filters">
            <div class="filter-field">
              <label for="riven-offer-kind">Type d’annonce</label>
              <select id="riven-offer-kind" bind:value={offerFilters.kind}>
                <option value="">Toutes</option><option value="direct">Ventes directes</option><option value="auction">Enchères</option>
              </select>
            </div>
            <div class="filter-field">
              <label for="riven-price-min">Platine minimum</label>
              <input id="riven-price-min" type="number" min="0" step="1" bind:value={offerFilters.priceMin}
                aria-invalid={invalidPrices} aria-describedby={invalidPrices ? 'riven-price-error' : undefined} />
            </div>
            <div class="filter-field">
              <label for="riven-price-max">Platine maximum</label>
              <input id="riven-price-max" type="number" min="0" step="1" bind:value={offerFilters.priceMax}
                aria-invalid={invalidPrices} aria-describedby={invalidPrices ? 'riven-price-error' : undefined} />
            </div>
            <div class="filter-field">
              <label for="riven-rolls-min">Relances minimum</label>
              <input id="riven-rolls-min" type="number" min="0" step="1" bind:value={offerFilters.rerollsMin}
                aria-invalid={invalidRerolls} aria-describedby={invalidRerolls ? 'riven-rerolls-error' : undefined} />
            </div>
            <div class="filter-field">
              <label for="riven-rolls-max">Relances maximum</label>
              <input id="riven-rolls-max" type="number" min="0" step="1" bind:value={offerFilters.rerollsMax}
                aria-invalid={invalidRerolls} aria-describedby={invalidRerolls ? 'riven-rerolls-error' : undefined} />
            </div>
          </div>
          <div class="offer-checks">
            <label class="offer-option" for="riven-offer-active"><input id="riven-offer-active" type="checkbox" bind:checked={offerFilters.activeOnly} /> Vendeurs en ligne ou en jeu</label>
            <label class="offer-option" for="riven-offer-hide-one"><input id="riven-offer-hide-one" type="checkbox" bind:checked={offerFilters.hideOne} /> Masquer les annonces à 1 platine</label>
          </div>
          {#if invalidPrices}<p id="riven-price-error" class="notice">Saisis des prix entiers positifs ou nuls, du minimum au maximum.</p>{/if}
          {#if invalidRerolls}<p id="riven-rerolls-error" class="notice">Saisis des nombres entiers de relances, du minimum au maximum.</p>{/if}
        </fieldset>
        {#if offers}
        <p role="status">{number.format(shownOffers.length)} / {number.format(offers.rows.length)} annonces{shownOffers.length > offerLimit ? ' · ' + offerLimit + ' affichées' : ''}</p>
        <div class="offer-grid">
          {#each shownOffers.slice(0, offerLimit) as offer (offer.id)}
            <article>
              {#if offer.similarity != null}<strong>Similarité · {offer.similarity} %</strong>{/if}
              <h4>{number.format(offer.price)} plat. · {offer.direct ? 'Vente directe' : offer.starting_price ? 'Prix de départ' : 'Achat immédiat'}</h4>
              {#if !offer.direct && offer.starting_price && offer.buyout_price}
                <p>Achat immédiat · {number.format(offer.buyout_price)} plat.</p>
              {/if}
              <p>{sellerStatus[offer.seller_status] ?? 'Présence inconnue'} · {offer.rerolls != null ? number.format(offer.rerolls) + ' relances' : 'Relances inconnues'}</p>
              {#if offer.attributes.length}
                <ul>
                  {#each offer.attributes as attr}<li><span>{attr.label}</span><strong>{attr.positive ? '+' : '−'}{number.format(Math.abs(attr.value))}</strong></li>{/each}
                </ul>
              {/if}
            </article>
          {:else}
            <p>Aucune offre pour ce filtre.</p>
          {/each}
        </div>
        {#if shownOffers.length > offerLimit}
          <button onclick={() => offerLimit += 20}>Afficher plus d’annonces</button>
        {/if}
        {/if}
{/snippet}

<style>
  .finder { display:grid; grid-template-columns:repeat(auto-fit,minmax(min(100%,16rem),1fr)); gap:1rem; margin-block:1rem; }
  .finder > div { min-width:0; background:var(--panel); padding:.85rem; border:1px solid var(--border); border-radius:8px; }
  .finder h2 { font-size:var(--type-small); letter-spacing:.06em; text-transform:uppercase; color:var(--muted); margin:0 0 .7rem; }
  .finder input:not([type=checkbox]), .slot select { width:100%; min-width:0; }
  .slot { display:grid; grid-template-columns:auto minmax(0,1fr) auto; align-items:center; gap:.4rem; margin:.4rem 0; font-size:var(--type-small); }
  .slot strong { color:#42da91; }
  .slot:last-child strong { color:#ff7279; }
  .choices { max-height:12rem; overflow:auto; display:grid; }
  .choices button { text-align:left; }
  .eras { border-block-end: 1px solid var(--border); gap: .3rem; }
  .eras button { padding: .5rem .75rem; border: 0; border-block-end: 2px solid transparent; border-radius: 0; background: transparent; color: var(--muted); }
  .eras button[aria-pressed=true] { border-block-end-color: var(--accent); color: var(--accent); }
  .riven-filters label { min-inline-size: 0; }
  .riven-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, max(270px, 19rem)), 1fr)); gap: 1.25rem; }
  .riven-grid[data-riven-card-size="compact"] { grid-template-columns: repeat(auto-fill, minmax(min(100%, 180px), 1fr)); gap: .75rem; }
  .riven-grid article { min-inline-size: 0; }
  .riven-card { display: grid; width: 100%; gap: .35rem; position: relative; text-align: start; padding: .75rem; overflow-wrap: anywhere; }
  .riven-card.full {
    width: min(100%, max(290px, 21rem)); margin-inline: auto; aspect-ratio: 316 / 400; grid-template-rows: 1fr;
    border: 0; background: var(--riven-template) center / 100% 100% no-repeat;
    color: #fff; padding: 0; font-family: "Segoe UI", system-ui, sans-serif;
    text-shadow: 0 1px 2px #000;
  }
  .riven-card-title { min-inline-size: 0; font-weight: 700; font-size: 1.1rem; }
  .riven-card-grade { color: var(--accent); font-weight: 800; }
  .riven-card-endo { font-size: var(--type-small); }
  .riven-card-stats { display: grid; gap: .1rem; font-size: max(14px, .95rem); font-weight: 500; }
  .riven-card-stats .negative { color: var(--warning); }
  .riven-card-meta { display: flex; justify-content: space-between; gap: .25rem; font-size: max(12px, .85rem); }
  .riven-rank { display: flex; justify-content: center; gap: .22rem; }
  .riven-rank i { width: .44rem; height: .44rem; border: 1px solid #53667c; background: #222c3c; }
  .riven-rank .filled { border-color: #5ec8ff; background: #5ec8ff; box-shadow: 0 0 6px #5ec8ff; }
  .riven-card.full > span { position: absolute; }
  .riven-card.full .riven-card-title { inset: 49% 12% auto; font-family: var(--electron-display, system-ui); font-size: max(17px, 1.2rem); text-align: center; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .riven-card.full .riven-card-grade { inset: 9% 15% auto auto; font-size: 1.15rem; color: #f0c95c; }
  .riven-card.full .riven-card-endo { inset: 18% 14% auto auto; font-size: max(13px, .9rem); font-weight: 600; background: #080b14e6; border-radius: 4px; padding: .08em .4em; }
  .riven-card.full .riven-card-stats { inset: 57% 13% auto; text-align: center; line-height: 1.32; }
  .riven-card.full .riven-card-stats > span { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
  .riven-card.full .riven-card-meta { inset: 83% 19% auto; line-height: 1.3; }
  .riven-card.full .negative { color: #ffda75; }
  .riven-card.full .riven-rank { inset: 93% 15% auto; }
  .veiled-group { margin-block: 1rem; }
  .veiled-group h2 { font-size: max(12px, .875rem); color: var(--muted); }
  .veiled-group h2 span { color: var(--muted); }
  .veiled-row { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem .75rem; width: 100%; margin-block: .5rem; padding: .625rem 1rem; text-align: start; background: var(--panel); font-size: var(--type-small); color: var(--muted); }
  .veiled-row strong { min-width: 4rem; font-size: max(12px, .875rem); color: var(--text); }
  .veiled-row strong + span { flex: 1 1 12rem; }
  .veiled-row progress { width: 5rem; accent-color: var(--accent); }
  .unseen-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 170px), 1fr)); gap: .65rem; }
  .unseen-grid button { display: grid; align-content: center; gap: .3rem; }
  .riven-detail { width: min(58rem, calc(100% - 2rem)); max-height: calc(100% - 2rem); padding: 1rem; background: var(--panel); color: inherit; border: 1px solid var(--border); border-radius: 8px; overflow-wrap: anywhere; }
  .riven-detail::backdrop { background: rgb(0 0 0 / 55%); }
  dl { display: flex; flex-wrap: wrap; gap: .75rem 1.5rem; }
  dt { color: var(--muted); }
  dd { margin: 0; }
  h3 { margin-bottom: .35rem; }
  ul { list-style: none; padding: 0; margin: 0; max-width: 35rem; }
  li { display: flex; justify-content: space-between; gap: 1rem; padding: .3rem 0; border-top: 1px solid var(--border); }
  li strong { color: var(--accent); }
  .offer-heading { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: .75rem; margin-block: 1.25rem .5rem; }
  .offer-option { display: flex; align-items: center; gap: .4rem; margin-block: .75rem; }
  .offer-filters { min-inline-size: 0; margin: .75rem 0 0; border: 1px solid var(--border); border-radius: 6px; }
  .offer-checks { display: flex; flex-wrap: wrap; column-gap: 1rem; }
  .offer-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr)); gap: .6rem; }
  .offer-grid article { padding: .8rem; border: 1px solid var(--border); border-radius: 6px; }
  .offer-grid h4, .offer-grid p { margin: 0 0 .4rem; }
  .riven-rank-preview { display: flex; flex-wrap: wrap; align-items: center; gap: .55rem; margin-block: .6rem; }
  .riven-traits { max-block-size: 15rem; }
  .riven-traits table { min-inline-size: 24rem; }
  .riven-traits tbody th { position: sticky; inset-inline-start: 0; background: var(--panel); }
  .riven-traits thead { z-index: 1; }
  .riven-traits small { display: block; color: var(--muted); font-weight: normal; }
  .riven-progress { display: grid; width: fit-content; gap: .25rem; }
  .riven-progress progress { accent-color: var(--accent); }
</style>
