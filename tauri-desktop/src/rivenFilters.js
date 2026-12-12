// RivenFinder.svelte (Electron 06fa6897). Match API keys, never translated labels.
export function scoreRivenOffers(offers, slots, requireNegative, minSimilarity) {
  const wanted = slots.filter(slot => slot.key);
  const matches = [];
  for (const offer of offers) {
    if (requireNegative && !offer.attributes.some(attr => !attr.positive)) continue;
    const missing = wanted.filter(slot =>
      !offer.attributes.some(attr => attr.key === slot.key && attr.positive === slot.positive));
    if (missing.some(slot => slot.required)) continue;
    const similarity = wanted.length ? Math.round(100 * (wanted.length - missing.length) / wanted.length) : 100;
    if (similarity > 0 && similarity >= (minSimilarity ?? 0)) matches.push({ ...offer, similarity });
  }
  return matches.sort((a, b) => b.similarity - a.similarity || a.price - b.price);
}

export const gradeFamilies = ['S', 'A', 'B', 'C', 'F'];

export function matchesRivenGrades(row, grade, attributeGrade) {
  return (!grade || Boolean(row.grade?.startsWith(grade)))
    && (!attributeGrade || row.attributes.some(attribute => attribute.grade === attributeGrade));
}

export function validBounds(min, max) {
  return [min, max].every(value => value === undefined || (Number.isSafeInteger(value) && value >= 0))
    && (min === undefined || max === undefined || min <= max);
}

function inRange(value, min, max) {
  if (min === undefined && max === undefined) return true;
  return value != null && (min === undefined || value >= min) && (max === undefined || value <= max);
}

export function filterRivenOffers(offers, filters) {
  const { kind, priceMin, priceMax, rerollsMin, rerollsMax, activeOnly, hideOne } = filters;
  if (!validBounds(priceMin, priceMax) || !validBounds(rerollsMin, rerollsMax)) return [];
  return offers.filter(offer =>
    (!kind || offer.direct === (kind === 'direct')) &&
    (!activeOnly || ['online', 'ingame'].includes(offer.seller_status)) &&
    (!hideOne || offer.price > 1) &&
    inRange(offer.price, priceMin, priceMax) &&
    inRange(offer.rerolls, rerollsMin, rerollsMax));
}
