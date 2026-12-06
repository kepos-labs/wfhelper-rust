export function verifiedOfferingSeason(catalogue, season, now) {
  const normalize = value => typeof value === 'string' ? value.trim().toLowerCase() : '';
  const expected = normalize(catalogue?.seasonAffiliation);
  return Boolean(expected && expected === normalize(season?.affiliation)
    && Number.isSafeInteger(season.start) && Number.isSafeInteger(season.end)
    && season.start <= now && now < season.end);
}

export function filterOfferingGroups(groups, category, query) {
  const needle = query.trim().toLowerCase();
  return groups
    .filter(group => !category || group.name === category)
    .map(group => ({ ...group, sections: group.sections.map(section => ({
      ...section, items: section.items.filter(item =>
        (item.name + ' ' + (item.label ?? '')).toLowerCase().includes(needle)),
    })).filter(section => section.items.length) }))
    .filter(group => group.sections.length);
}
