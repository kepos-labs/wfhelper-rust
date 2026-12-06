export function matchesProfitTakerFilters(row, squad, status) {
  if (squad === 'unknown') {
    if (row.squad_size != null) return false;
  } else if (squad !== 'all' && row.squad_size !== Number(squad)) {
    return false;
  }
  if (status === 'eligible') return row.timings?.exclusion === null;
  if (status === 'bugged') return row.bugged === true;
  if (status === 'incomplete') return row.complete !== true || row.aborted === true;
  return true;
}
