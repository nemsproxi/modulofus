import './theme.css'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { mount } from 'svelte'
import { inTauri } from './api'
import App from './App.svelte'

// Dans un navigateur, l'adresse choisit la fenêtre à montrer : index.html#windows
const label = inTauri ? getCurrentWindow().label : location.hash.slice(1) || 'launcher'
mount(App, { target: document.getElementById('app')!, props: { label } })
