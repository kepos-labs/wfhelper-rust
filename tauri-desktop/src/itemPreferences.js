import { excludeFoundryClaims, saveExcludeFoundryClaims } from './syndicateSettings.js';

export const founderKey = 'wfhelper.mastery.hide-founder';
const keys = {
  M: 'wf_show_mastered_badges',
  C: 'wf_show_owned_parent_badges',
  F: 'wf_show_foundry_ready_badges',
  V: 'wf_show_vaulted_badges',
};
export const badgeTitles = {
  M: 'Maîtrisé', C: 'Équipement parent possédé', F: 'Prêt à récupérer', V: 'En voûte',
};

export function readItems() {
  const values = { pending: excludeFoundryClaims(), founder: false, M: true, C: true, F: true, V: true };
  try {
    values.founder = localStorage.getItem(founderKey) === 'true';
    for (const [letter, key] of Object.entries(keys)) {
      values[letter] = localStorage.getItem(key) !== '0';
    }
  } catch { /* Use defaults if the webview blocks storage. */ }
  return values;
}

export function saveItemOption(option, checked) {
  if (option === 'pending') return saveExcludeFoundryClaims(checked);
  try {
    if (option === 'founder') localStorage.setItem(founderKey, String(checked));
    else localStorage.setItem(keys[option], checked ? '1' : '0');
    return true;
  } catch { return false; }
}
