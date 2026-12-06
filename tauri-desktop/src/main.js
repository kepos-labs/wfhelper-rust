import { mount } from 'svelte';
import App from './App.svelte';
import './style.css';
import { initializeAppearance } from './appearanceSettings.js';
import WorldDetached from './WorldDetached.svelte';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { detachedWorldPanel } from './worldDetached.js';

initializeAppearance();
const target = document.getElementById('app');
const label = window.__TAURI_INTERNALS__?.metadata?.currentWindow ? getCurrentWindow().label : null;
const panel = detachedWorldPanel(location.search, label);
if (panel) {
  mount(WorldDetached, { target, props: { panel } });
} else {
  mount(App, { target });
}
