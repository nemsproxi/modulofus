import { listen } from '@tauri-apps/api/event'
import { onMount, untrack } from 'svelte'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { backend, inTauri } from '../api'
import { asleep, getPlace } from './shell.svelte'

/** Deux mises à jour d'une fenêtre sont espacées d'au moins ça : un clic dans l'HDV en annonce souvent trois ou quatre d'affilée.
 * Moins quand le joueur est dans la fenêtre : il attend le résultat de son geste. */
const pace = () => (document.hasFocus() ? 120 : 400)

/** Compteur qui avance quand l'atelier change, ici ou dans une autre fenêtre, et chaque minute pour les âges. Le premier
 * changement compte tout de suite, ceux qui le suivent de près sont réunis. Une fenêtre masquée ou repliée se met à jour quand
 * elle revient, sauf avec `always`. */
export function changes({ always = false } = {}) {
  let count = $state(0)
  let late = false
  let rest: ReturnType<typeof setTimeout> | undefined
  const bump = () => {
    late = rest !== undefined || (!always && asleep())
    if (late) return
    count += 1
    rest = setTimeout(() => { rest = undefined; if (late) bump() }, pace())
  }
  $effect(() => { if (!asleep() && late) untrack(bump) })
  onMount(() => {
    const stop = inTauri ? listen('workshop', bump) : null
    const timer = setInterval(() => { clearTimeout(rest); rest = undefined; bump() }, 60_000)
    return () => { clearInterval(timer); clearTimeout(rest); void stop?.then((f) => f()) }
  })
  return { get count() { return count }, /** Dans l'appli, le moteur prévient déjà toutes les fenêtres. */ bump: () => { if (!inTauri) count += 1 } }
}

/** L'heure, en secondes, à la seconde près tant que la fenêtre se voit. */
export function clock() {
  let now = $state(Date.now() / 1000)
  $effect(() => {
    if (asleep()) return
    const set = () => { now = Date.now() / 1000 }
    set()
    const tick = setInterval(set, 1000)
    return () => clearInterval(tick)
  })
  return { get now() { return now }, set: () => { now = Date.now() / 1000 } }
}

/** `on` : la souris est dans la fenêtre. Rien ne doit alors y arriver ni en partir de soi-même : un clic tomberait à côté. */
export function mouse() {
  let on = $state(false)
  onMount(() => {
    const root = document.documentElement
    const [enter, leave] = [() => { on = true }, () => { on = false }]
    root.addEventListener('pointerover', enter)
    root.addEventListener('pointerleave', leave)
    return () => { root.removeEventListener('pointerover', enter); root.removeEventListener('pointerleave', leave) }
  })
  // Fenêtre masquée, la sortie de la souris n'est pas dite.
  $effect(() => { if (asleep()) on = false })
  return { get on() { return on && !asleep() } }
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
