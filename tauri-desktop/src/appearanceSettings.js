const storageKey = 'wfhelper.color-scheme';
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
