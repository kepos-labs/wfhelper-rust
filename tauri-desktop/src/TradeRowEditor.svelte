<script>
  let { row, tradeKinds, time, saving, error, onSave, onClose, dialog = $bindable(), form = $bindable() } = $props();

  // Read validity from the number input itself. A bad partial input and
  // a deliberately cleared optional field both have an empty string value.
  let invalid = $state({});
  const blocked = $derived(saving || Object.values(invalid).some(Boolean));

  function validate(event) {
    const field = event.currentTarget;
    invalid[field.name] = !field.validity.valid;
  }

  function cancel(event) {
    event.preventDefault();
    if (!saving) onClose();
  }

  function submit(event) {
    event.preventDefault();
    if (!blocked && event.currentTarget.reportValidity()) onSave(event);
  }
</script>

{#snippet amount(id, name, label, value, required = false)}
  <label for={id}>
    {label}
    <input {id} {name} type="number" min="0" max={required ? 10000000 : 10000000000} step="1"
      value={value ?? ''} {required} oninput={validate} aria-invalid={Boolean(invalid[name])}
      aria-describedby={invalid[name] ? id + '-error' : required ? undefined : 'ledger-optional'} />
    {#if invalid[name]}
      <span class="error" id={id + '-error'}>Entier de 0 à {required ? '10 000 000' : '10 000 000 000'} attendu.</span>
    {/if}
  </label>
{/snippet}

<dialog bind:this={dialog} aria-labelledby="ledger-edit-title" oncancel={cancel}>
  <form bind:this={form} onsubmit={submit} aria-labelledby="ledger-edit-title" data-analysis-row-editor={row.id}>
    <header>
      <h2 id="ledger-edit-title">Corriger l’échange du {time.format(new Date(row.date))}</h2>
      <p id="ledger-optional">Correction locale. Laisse les crédits et la taxe vides si inconnus.</p>
    </header>
    <fieldset disabled={saving} aria-label="Détails de l’échange">
      {@render amount('ledger-platinum', 'platChange', 'Platine (obligatoire)', row.platinum, true)}
      <label for="ledger-partner">
        Partenaire
        <input id="ledger-partner" name="partner" value={row.partner ?? ''} maxlength="120"
          spellcheck="false" autocapitalize="none" autocomplete="off" aria-describedby="ledger-partner-help" />
        <span class="visually-hidden" id="ledger-partner-help">Vide pour effacer le partenaire enregistré.</span>
      </label>
      <label for="ledger-type">
        Type
        <select id="ledger-type" name="type" value={tradeKinds[row.kind]}>
          {#each Object.entries(tradeKinds) as [label, value] (value)}<option {value}>{label}</option>{/each}
        </select>
      </label>
      <div class="costs">
        {@render amount('ledger-credits', 'credits', 'Crédits', row.credits)}
        {@render amount('ledger-tax', 'tradeTax', 'Taxe', row.tax)}
      </div>
    </fieldset>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <footer>
      <button type="button" disabled={saving} onclick={onClose}>Annuler</button>
      <button type="submit" disabled={blocked}>{saving ? 'Enregistrement…' : 'Enregistrer la correction'}</button>
    </footer>
  </form>
</dialog>

<style>
  dialog { width: min(32rem, 92vw); max-height: 92dvh; padding: 1rem; color: inherit; background: var(--panel); border: 1px solid var(--border); border-radius: .8rem; }
  dialog::backdrop { background: rgb(0 0 0 / .55); }
  form, fieldset, .costs { display: grid; gap: .75rem; min-width: 0; }
  fieldset { margin: 0; padding: 0; border: 0; }
  header, label { display: flex; flex-direction: column; min-width: 0; gap: .25rem; color: var(--muted); font-size: var(--type-small); line-height: 1rem; }
  h2 { margin: 0; font-size: max(12px, .875rem); line-height: 1.25rem; text-transform: uppercase; letter-spacing: .05em; }
  p { margin: 0; }
  .costs { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  input, select { box-sizing: border-box; width: 100%; max-width: 100%; min-width: 0; border-radius: .4rem; }
  input, select { color: light-dark(#232937, #e8e4dc); }
  input { height: 2.4rem; padding: .5rem .65rem; background: var(--reward-card); font-size: max(12px, .95rem); }
  select { height: 2rem; padding: .2rem .4rem; background: var(--panel); font-size: var(--type-small); }
  .error { color: var(--electron-danger); font-size: var(--type-small); overflow-wrap: anywhere; }
  .visually-hidden { position: absolute; width: 1px; height: 1px; clip-path: inset(50%); overflow: hidden; white-space: nowrap; }
  footer { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: .5rem; }
  button { font-size: var(--type-small); padding: .25rem .625rem; line-height: 1rem; background: var(--panel); color: var(--muted); }
  button[type=submit] { background: color-mix(in srgb, var(--accent) 18%, transparent); border-color: var(--accent); color: var(--accent); font-weight: 600; }
  button:disabled { opacity: .5; }
</style>
