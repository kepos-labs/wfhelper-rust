import { mount } from 'svelte';
import App from './App.svelte';
import './style.css';
import { initializeAppearance } from './appearanceSettings.js';

initializeAppearance();
mount(App, { target: document.getElementById('app') });
