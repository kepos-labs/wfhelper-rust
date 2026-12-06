<script>
  import { tick } from 'svelte';
  import { cleanProfitTakerTags, maxProfitTakerTagLength, maxProfitTakerTags, tagKey } from './profitTakerTags.js';

  let { tags, override, onSave } = $props();
  const id = $props.id();
  let draft = $state('');
  let message = $state('');
  let error = $state('');
  let input = $state(null);

  function persist(next) {
    try {
      onSave(next);
      error = '';
      message = next === null ? 'Étiquettes de la source rétablies.' : 'Étiquettes enregistrées dans cette application.';
      return true;
    } catch (reason) {
      message = '';
      error = String(reason);
      return false;
    }
  }

  function add(event) {
    event.preventDefault();
    const [tag] = cleanProfitTakerTags([draft]);
    if (!tag) return;
    if (tags.some(existing => tagKey(existing) === tagKey(tag))) {
      error = 'Cette étiquette existe déjà.';
      return;
    }
    if (tags.length >= maxProfitTakerTags) {
      error = 'Douze étiquettes au maximum.';
      return;
    }
    if (persist([...tags, tag])) draft = '';
  }

  async function remove(tag) {
    if (!persist(tags.filter(value => value !== tag))) return;
    await tick();
    input?.focus();
  }
</script>

<form class="pt-tags" aria-label="Modifier les étiquettes" onsubmit={add}>
  <ul aria-label="Étiquettes de la partie">
    {#each tags as tag (tag)}
      <li><span>{tag}</span><button type="button" aria-label={`Retirer l’étiquette ${tag}`} onclick={() => remove(tag)}>Retirer</button></li>
    {/each}
  </ul>
  <div>
    <label for={id}>Nouvelle étiquette</label>
    <input {id} bind:this={input} maxlength={maxProfitTakerTagLength} bind:value={draft}
      aria-describedby={id + '-help'} oninput={() => { error = ''; }} />
    <button type="submit">Ajouter</button>
    {#if override}<button type="button" onclick={() => persist(null)}>Rétablir les étiquettes de la source</button>{/if}
  </div>
  <small id={id + '-help'}>Au maximum douze étiquettes de 32 caractères par partie.</small>
  <p role="status">{message}</p>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
</form>

<style>
  .pt-tags { margin-block: 1rem; }
  .pt-tags ul, .pt-tags div, .pt-tags li { display: flex; flex-wrap: wrap; align-items: center; gap: .45rem; }
  .pt-tags ul { padding: 0; }
  .pt-tags li { padding: .2rem .35rem; background: var(--control); border: 1px solid var(--border); border-radius: .35rem; }
  .pt-tags p:empty, .pt-tags ul:empty { margin: 0; }
</style>
