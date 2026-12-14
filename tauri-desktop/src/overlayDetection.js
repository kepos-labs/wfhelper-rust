const key = 'wfhelper-rust:overlay-detection';

function normalize(value) {
  const scale = value?.scale;
  return {
    autoTrigger: value?.autoTrigger !== false,
    autoScale: value?.autoScale !== false,
    scale: Number.isInteger(scale) && scale >= 50 && scale <= 100 ? scale : 100,
  };
}

export function readOverlayDetection(browser = globalThis) {
  try { return normalize(JSON.parse(browser.localStorage.getItem(key))); }
  catch { return normalize(null); }
}

export function saveOverlayDetection(value, browser = globalThis) {
  try {
    browser.localStorage.setItem(key, JSON.stringify(normalize(value)));
    return true;
  } catch { return false; }
}
