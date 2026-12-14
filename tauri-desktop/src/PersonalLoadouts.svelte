<script>
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';

  import { parsePersonalProfile } from '../../services/personalProfileParser.ts';
  import { itemNames } from './itemLanguage.js';
  import PersonalStats from './PersonalStats.svelte';

  let profile = $state.raw(null);
  let names = $state.raw({});
  let onlineWarning = $state('');
  let retryAt = $state(0);
  let now = $state(Date.now());
  const remaining = $derived(Math.max(0, Math.ceil((retryAt - now) / 1000)));
  const categories = { Suits: 'Warframe', LongGuns: 'Arme principale', Pistols: 'Arme secondaire', Melee: 'Mêlée' };
  const groups = { pricol: 'Palette principale', attcol: 'Attachements', syancol: 'Syandana', sigcol: 'Sigils' };
  const channels = {
    t0: 'Primaire', t1: 'Secondaire', t2: 'Tertiaire', t3: 'Accents',
    m0: 'Émissif', m1: 'Émissif secondaire', en: 'Énergie', e1: 'Énergie secondaire',
  };

  let data = $state.raw(null);
  let busy = $state(false);
  let warning = $state('');
  let preset = $state(0);
  let category = $state('');
  let appearanceOverride = $state(null);
  let modsOverride = $state(null);
  let alive = true;
  const refreshInterval = 5000;
  const loadout = $derived(data?.loadouts?.[preset]);
  const slot = $derived(loadout?.slots.find(entry => entry.category === category) ?? loadout?.slots[0]);
  const configs = $derived(slot?.item?.configs ?? []);
  const appearance = $derived(configs[appearanceOverride ?? slot?.item?.activeAppearance]);
  const mods = $derived(configs[modsOverride ?? slot?.item?.activeMods]);

  function selectPreset(index) {
    preset = index;
    category = '';
    appearanceOverride = modsOverride = null;
  }

  function selectCategory(next) {
    category = next;
    appearanceOverride = modsOverride = null;
  }

  async function refresh(interactive = false) {
    if (busy) return;
    busy = true;
    if (interactive) warning = '';
    try {
      if (interactive && data?.personal?.available && !remaining) {
        try {
          const report = await invoke('refresh_online_codex', { accountId: null, useBoundAccount: true });
          onlineWarning = report.warning ?? '';
        } catch (reason) { onlineWarning = String(reason); }
      }
      const next = await invoke('personal_loadouts', { seen: data?.personal?.updated ?? null });
      if (!alive) return;
      if (JSON.stringify(next?.loadouts) !== JSON.stringify(data?.loadouts)) selectPreset(0);
      if (next?.personal?.payload) {
        profile = parsePersonalProfile(next.personal.payload);
        void itemNames(invoke).then(value => { if (alive) names = value ?? {}; }).catch(() => {});
      } else if (!next?.personal?.updated) {
        profile = null;
      }
      now = Date.now();
      retryAt = now + (next?.personal?.retry ?? 0);
      data = next;
      warning = '';
    } catch {
      if (alive) warning = 'Lecture des configurations sauvegardées indisponible.';
    } finally {
      if (alive) busy = false;
    }
  }

  onMount(() => {
    void refresh();
    const timer = setInterval(refresh, refreshInterval);
    const clock = setInterval(() => { if (remaining > 0) now = Date.now(); }, 1000);
    return () => { alive = false; clearInterval(timer); clearInterval(clock); };
  });

  function optionName(config, index) {
    return config.name || 'Configuration ' + (index + 1);
  }
</script>

<section class="personal-loadouts" data-personal-profile aria-labelledby="personal-loadouts-title">
  <header>
    <div>
      <h2 id="personal-loadouts-title" data-profile-name>{profile?.displayName || 'Profil personnel'}</h2>
      <div class="metadata">
        {#if profile?.masteryRank != null}<span>Rang de maîtrise · {profile.masteryRank}</span>{/if}
        {#if profile?.registeredAt}<span>Inscription · {new Date(profile.registeredAt).toLocaleDateString('fr-FR')}</span>{/if}
      </div>
      <p>{data?.personal?.available ? 'Carrière du profil Warframe · Maîtrise → Codex' : 'Inventaire local'}</p>
    </div>
    <div class="refresh">
      <button type="button" data-profile-refresh disabled={busy || (remaining > 0 && data?.personal?.available)}
        onclick={() => refresh(true)}>{data?.personal?.available ? 'Actualiser le profil Warframe' : 'Actualiser les configurations'}</button>
      {#if data?.personal?.updated}<small>Mis à jour le {new Date(data.personal.updated).toLocaleString('fr-FR')}</small>{/if}
      {#if remaining && data?.personal?.available}<small>Prochaine actualisation dans {remaining} s</small>{/if}
    </div>
  </header>
  {#if busy && !data}<p role="status">Lecture de l’inventaire…</p>{/if}
  {#if warning}<p role="alert">{warning}</p>{/if}
  {#if onlineWarning}<p class="notice" role="status">{onlineWarning}</p>{/if}
  {#if !profile && data}
    <p class="hint">{data.personal?.available
      ? 'Actualise le profil Warframe pour charger les statistiques de carrière de cette session.'
      : 'Associe un profil dans Maîtrise → Codex pour consulter les statistiques de carrière.'}</p>
  {/if}
  <PersonalStats {profile} {names}>
  <h3>Configurations sauvegardées</h3>
  {#if data?.warning}<p class="notice" role="status">{data.warning}</p>{/if}
  {#if data?.loadouts?.length === 0}<p>Aucune configuration sauvegardée dans cet inventaire.</p>{/if}
  {#if loadout}
    <div class="profile-field">
      <label for="profile-loadout">Configuration sauvegardée</label>
      <select id="profile-loadout" value={preset} onchange={(event) => selectPreset(Number(event.currentTarget.value))}>
        {#each data.loadouts as entry, index}
          <option value={index}>{optionName(entry, index)}</option>
        {/each}
      </select>
    </div>
    {#if loadout.slots.length}
      <fieldset>
        <legend>Équipement</legend>
        <div class="loadout-slots">
          {#each loadout.slots as entry (entry.category)}
            <button type="button" aria-pressed={slot?.category === entry.category}
              onclick={() => selectCategory(entry.category)}>
              <strong>{categories[entry.category]}</strong><span>{entry.item?.name ?? 'Indisponible'}</span>
            </button>
          {/each}
        </div>
      </fieldset>
    {:else}
      <p>Aucun équipement renseigné dans cette configuration.</p>
    {/if}
    {#if slot?.item}
      {#if slot.item.hiddenWhenHolstered === true}<p>Masqué dans le dos.</p>{/if}
      {#if configs.length}
        <div class="loadout-configs">
          <section aria-labelledby="profile-appearance-title">
            <h3 id="profile-appearance-title">Apparence</h3>
            <div class="profile-field">
              <label for="profile-appearance">Configuration d’apparence</label>
              <select id="profile-appearance" value={appearanceOverride ?? slot.item.activeAppearance ?? ''}
                onchange={(event) => { appearanceOverride = Number(event.currentTarget.value); }}>
                <option value="" disabled>Configuration non renseignée</option>
                {#each configs as entry, index}<option value={index}>{optionName(entry, index)}</option>{/each}
              </select>
            </div>
            {#if appearance}
              {#if appearance.skins?.length}
                <ul>
                  {#each appearance.skins as skin (skin.slot)}
                    <li>Emplacement {skin.slot + 1} · {skin.name ?? 'Cosmétique non résolu'}</li>
                  {/each}
                </ul>
              {:else}
                <p>{appearance.skins ? 'Aucun cosmétique équipé.' : 'Cosmétiques non renseignés.'}</p>
              {/if}
              {#each Object.entries(appearance.colors) as [group, swatches] (group)}
                <h4>{groups[group]}</h4>
                <ul class="loadout-colors">
                  {#each Object.entries(swatches) as [key, color] (key)}
                    <li><span class="swatch" style:--swatch={color}>{channels[key]}</span> <code>{color}</code></li>
                  {/each}
                </ul>
              {/each}
            {/if}
          </section>
          <section aria-labelledby="profile-mods-title">
            <h3 id="profile-mods-title">Mods et Arcanes</h3>
            <div class="profile-field">
              <label for="profile-mods">Configuration de mods</label>
              <select id="profile-mods" value={modsOverride ?? slot.item.activeMods ?? ''}
                onchange={(event) => { modsOverride = Number(event.currentTarget.value); }}>
                <option value="" disabled>Configuration non renseignée</option>
                {#each configs as entry, index}<option value={index}>{optionName(entry, index)}</option>{/each}
              </select>
            </div>
            {#if mods}
              {#if mods.upgrades?.length}
                <ul>
                  {#each mods.upgrades as mod (mod.slot)}
                    <li>Emplacement {mod.slot + 1} · {mod.name ?? 'Mod ou Arcane non résolu'} ·
                      {mod.rank == null ? 'Rang non renseigné' : 'Rang ' + mod.rank}</li>
                  {/each}
                </ul>
              {:else}
                <p>{mods.upgrades ? 'Aucun mod équipé.' : 'Mods non renseignés.'}</p>
              {/if}
            {/if}
          </section>
        </div>
      {:else}
        <p>Apparence et mods indisponibles pour cet équipement.</p>
      {/if}
    {:else if slot}
      <p>L’équipement de cet emplacement est absent de l’instantané.</p>
    {/if}
  {/if}
  </PersonalStats>
</section>

<style>
  .personal-loadouts { container-type: inline-size; padding: 1rem; min-width: 0; }
  .personal-loadouts header { display: flex; flex-wrap: wrap; align-items: flex-start; justify-content: space-between; gap: .75rem; margin-bottom: 1rem; }
  .personal-loadouts h2 { font-size: 1.5rem; line-height: 1.3; font-weight: 600; }
  .personal-loadouts header p, .refresh small, .hint { color: var(--muted); font-size: var(--type-small); }
  .refresh { display: grid; justify-items: end; gap: .35rem; }
  .metadata { color: var(--muted); display: flex; flex-wrap: wrap; gap: .3rem 1rem; margin-block: .3rem .5rem; }
  .personal-loadouts h2, .personal-loadouts header p { margin: 0; }
  .profile-field { display: grid; gap: .3rem; max-inline-size: 24rem; margin-block: .75rem; }
  .loadout-slots, .loadout-configs { display: grid; grid-template-columns: repeat(auto-fit,minmax(min(100%, 13rem),1fr)); gap: .7rem; }
  .loadout-slots button { display: grid; gap: .25rem; text-align: start; white-space: normal; }
  .loadout-configs { margin-block-start: .8rem; }
  .loadout-configs section { background: var(--panel); border: 1px solid var(--border); border-radius: .6rem; padding: .8rem; }
  .loadout-configs h3, .loadout-configs h4 { margin: 0; }
  .loadout-colors { list-style: none; padding: 0; margin-block-end: 1rem; }
  .swatch::before { content: ''; display: inline-block; inline-size: .9rem; block-size: .9rem; margin-inline-end: .3rem;
    vertical-align: middle; border: 1px solid var(--border); background: var(--swatch); }
</style>
