import { listen } from '@tauri-apps/api/event'
import { onMount } from 'svelte'
import { inTauri } from '../api'

/** Compteur qui avance quand l'atelier change, ici ou dans une autre fenêtre, et chaque minute pour les âges. */
export function changes() {
  let count = $state(0)
  onMount(() => {
    const bump = () => { count += 1 }
    const stop = inTauri ? listen('workshop', bump) : null
    const timer = setInterval(bump, 60_000)
    return () => { clearInterval(timer); void stop?.then((f) => f()) }
  })
  return { get count() { return count }, /** Dans l'appli, le moteur prévient déjà toutes les fenêtres. */ bump: () => { if (!inTauri) count += 1 } }
}
