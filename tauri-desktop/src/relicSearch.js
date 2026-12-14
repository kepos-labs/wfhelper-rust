const refinementTokens = new Map([
  ['intacte', 0], ['intact', 0], ['exceptionnelle', 1], ['exceptional', 1],
  ['impeccable', 2], ['flawless', 2], ['eclatante', 3], ['radiant', 3],
]);

const normalize = (value) => value.toLocaleLowerCase('fr').normalize('NFD')
  .replace(/\p{M}+/gu, '').replace(/['’]/g, '').replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
const compact = (value) => value.replaceAll(' ', '');

export function relicSearchQuery(query) {
  const grades = new Set();
  const words = normalize(query).split(' ').filter((word) => {
    if (!word) return false;
    const grade = refinementTokens.get(word);
    if (grade === undefined) return true;
    grades.add(grade);
    return false;
  });
  return { grades: [...grades], words, text: words.join(' '), compactText: words.join('') };
}

export function relicSearchTerms(relic) {
  const values = [relic.name, ...[...relic.variants, relic.unrefined]
    .flatMap(variant => variant?.rewards.flatMap(reward => reward.displayName
      ? [reward.name, reward.displayName] : [reward.name]) ?? [])];
  const terms = new Set();
  for (const value of values) {
    const term = normalize(value);
    if (!term) continue;
    terms.add(term);
    const shortened = term.split(' ').filter(word => !['prime', 'blueprint', 'schema'].includes(word)).join(' ');
    if (shortened) terms.add(shortened);
  }
  return [...terms].map(text => ({ text, flat: compact(text), words: new Set(text.split(' ')) }));
}

export function matchesRelicSearch(relic, terms, query, hasInventory) {
  if (hasInventory && query.grades.length && !query.grades.some(grade => relic.counts[grade] > 0)) return false;
  return !query.text || terms.some(term => term.text.includes(query.text) || term.flat.includes(query.compactText)
    || (query.words.length > 1 && query.words.every(word => term.words.has(word))));
}
