import { listen } from '@tauri-apps/api/event'
import { onMount } from 'svelte'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { backend, inTauri } from '../api'
import { getPlace } from './shell.svelte'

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

/** Un objet vient d'être reconnu dans Dofus. */
export function onSeen(show: (item: number) => void) {
  onMount(() => {
    const stop = inTauri ? listen<number>('seen', (e) => show(e.payload)) : null
    return () => void stop?.then((f) => f())
  })
}

/** Une autre fenêtre demande de montrer un objet ou un monstre précis. */
export function onTarget(show: (target: string) => void) {
  const id = getPlace()?.id
  // La recherche flottante n'est la fenêtre d'aucun module : personne ne lui demande rien.
  if (!id) return
  onMount(() => {
    const take = () => void backend.invoke<string | null>('take_target', { id }).then((t) => { if (typeof t === 'string') show(t) })
    const stop = inTauri ? getCurrentWindow().listen('target', take) : null
    // Après l'abonnement, pour ne manquer aucune demande.
    void Promise.resolve(stop).then(take)
    return () => void stop?.then((f) => f())
  })
}
