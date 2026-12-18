import { mount } from 'svelte';
import './mockup.css';
import './app.css';
import App from './App.svelte';
import Panel from './Panel.svelte';
import { getCurrentWindow } from '@tauri-apps/api/window';

mount(getCurrentWindow().label === 'panel' ? Panel : App, { target: document.getElementById('app') });
