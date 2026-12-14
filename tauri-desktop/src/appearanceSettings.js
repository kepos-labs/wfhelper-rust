const storageKey = 'wfhelper.color-scheme';
const styleKey = 'wfhelper.appearance-style';
export const palettes = [
  ['gold', 'Or', '#805f1f', '#d4a843'],
  ['sky', 'Azur', '#155da3', '#7bbcff'],
  ['mint', 'Menthe', '#116753', '#59d5ad'],
  ['iris', 'Iris', '#6439a1', '#be9cff'],
  ['rose', 'Rose', '#9c2858', '#ff96be'],
];
export const corners = [['sharp', 'Droits'], ['soft', 'Adoucis'], ['round', 'Arrondis']];

export function normalizeStyle(input) {
  return {
    palette: palettes.some(([key]) => key === input?.palette) ? input.palette : 'gold',
    corners: corners.some(([key]) => key === input?.corners) ? input.corners : 'soft',
    contrast: input?.contrast === true,
  };
}

function applyStyle(browser, style) {
  const root = browser.document.documentElement;
  const [, , light, dark] = palettes.find(([id]) => id === style.palette);
  if (style.palette === 'gold') root.style.removeProperty('--custom-accent');
  else root.style.setProperty('--custom-accent', `light-dark(${light}, ${dark})`);
  root.dataset.appearancePalette = style.palette;
  root.dataset.appearanceCorners = style.corners;
  root.dataset.appearanceContrast = String(style.contrast);
}

export function getStyle(browser = window) {
  const { appearancePalette, appearanceCorners, appearanceContrast } = browser.document.documentElement.dataset;
  return normalizeStyle({ palette: appearancePalette, corners: appearanceCorners, contrast: appearanceContrast === 'true' });
}

export function saveStyle(input, browser = window) {
  const style = normalizeStyle(input);
  applyStyle(browser, style);
  return savePreference(browser, styleKey, JSON.stringify(style));
}
const textScaleKey = 'wfhelper.text-scale';
const textScaleProperty = '--app-text-scale';
export const textScaleRange = { min: 75, max: 150, step: 5, defaultValue: 100 };

function normalizeAppearance(value) {
  return value === 'light' || value === 'dark' ? value : 'system';
}

function schemeMeta(browser) {
  return browser.document.querySelector('meta[name="color-scheme"]');
}

function applyAppearance(browser, appearance) {
  schemeMeta(browser).content = appearance === 'system' ? 'light dark' : appearance;
}

function readPreference(browser, key) {
  try {
    return browser.localStorage.getItem(key);
  } catch {
    return null;
  }
}

function savePreference(browser, key, value) {
  try {
    if (value === null) browser.localStorage.removeItem(key);
    else browser.localStorage.setItem(key, value);
    return true;
  } catch {
    return false;
  }
}

function normalizeTextScale(value) {
  const scale = Number(value);
  const { min, max, step, defaultValue } = textScaleRange;
  return scale >= min && scale <= max && (scale - min) % step === 0 ? scale : defaultValue;
}

function applyTextScale(browser, scale) {
  const style = browser.document.documentElement.style;
  if (scale === textScaleRange.defaultValue) style.removeProperty(textScaleProperty);
  else style.setProperty(textScaleProperty, String(scale / 100));
}

export function initializeAppearance(browser = window) {
  applyAppearance(browser, normalizeAppearance(readPreference(browser, storageKey)));
  applyTextScale(browser, normalizeTextScale(readPreference(browser, textScaleKey)));
  const stored = readPreference(browser, styleKey);
  if (stored) {
    try { applyStyle(browser, normalizeStyle(JSON.parse(stored))); }
    catch { /* Leave the built-in palette intact on a malformed preference. */ }
  }
}

export function getAppearance(browser = window) {
  return normalizeAppearance(schemeMeta(browser).content);
}

export function saveAppearance(value, browser = window) {
  const appearance = normalizeAppearance(value);
  applyAppearance(browser, appearance);
  return savePreference(browser, storageKey, appearance === 'system' ? null : appearance);
}

export function getTextScale(browser = window) {
  const applied = browser.document.documentElement.style.getPropertyValue(textScaleProperty);
  return normalizeTextScale(Math.round(Number(applied) * 100));
}

export function saveTextScale(value, browser = window) {
  const scale = normalizeTextScale(value);
  applyTextScale(browser, scale);
  return savePreference(browser, textScaleKey, scale === textScaleRange.defaultValue ? null : String(scale));
}
