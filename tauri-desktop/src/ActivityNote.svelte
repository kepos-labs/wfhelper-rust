<script>
  import { activityNoteLimit, readActivityNote, saveActivityNote } from './activityNotes.js';

  let { noteKey } = $props();
  const id = $props.id();
  let saved = $state('');
  let draft = $state('');
  let status = $state('');
  let error = $state('');
  let available = $state(true);

  $effect(() => {
    try {
      saved = draft = readActivityNote(noteKey);
    } catch {
      available = false;
      error = 'Le stockage local est indisponible.';
    }
  });

  function persist(note) {
    status = '';
    error = '';
    try {
      saved = draft = saveActivityNote(noteKey, note);
      status = saved ? 'Note enregistrée.' : 'Note supprimée.';
    } catch {
      error = 'Enregistrement indisponible. La note précédente est conservée.';
    }
  }
</script>

<form class="activity-note" onsubmit={(event) => {
  event.preventDefault();
  persist(draft);
}}>
  <label for={id}>Note personnelle</label>
  <textarea {id} rows="3" maxlength={activityNoteLimit} bind:value={draft} disabled={!available}
    aria-describedby={id + '-storage'}></textarea>
  <p id={id + '-storage'}>Enregistrée dans cette application.</p>
  <div class="activity-note-actions">
    <button disabled={!available || draft.trim() === saved}>Enregistrer</button>
    {#if saved}<button type="button" onclick={() => persist('')}>Supprimer la note</button>{/if}
  </div>
  <p class="activity-note-status" role="status">{status}</p>
  {#if error}<p class="notice" role="alert">{error}</p>{/if}
</form>

<style>
  .activity-note { display: grid; gap: .35rem; margin-block: 1rem .25rem; }
  .activity-note label { font-weight: 650; }
  .activity-note textarea {
    inline-size: min(100%, 38rem);
    min-block-size: 4.5rem;
    resize: vertical;
    font: inherit;
    color: inherit;
    background: var(--control);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: .5rem .65rem;
  }
  .activity-note-actions { display: flex; flex-wrap: wrap; gap: .5rem; }
  .activity-note-status:empty { margin: 0; }
</style>
