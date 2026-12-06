const storageKey = 'wfhelper.relic-era';

export function readRelicEra(eras, browser = globalThis) {
  try {
    const saved = browser.localStorage.getItem(storageKey);
    if (eras.includes(saved)) return saved;
  } catch {
    // The default era remains available when this preference cannot be read.
  }
  return eras[0];
}

export function writeRelicEra(era, eras, browser = globalThis) {
  if (!eras.includes(era)) return;
  try {
    browser.localStorage.setItem(storageKey, era);
  } catch {
    // The current selection still applies when local storage is unavailable.
  }
}
