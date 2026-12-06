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
