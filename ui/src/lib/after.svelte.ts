import { type AppState, backend, type ModuleId } from '../api'
import type { Batch, Round, Shopping } from '../workshop'
import type { IconName } from './icons'
import { said } from './round'
import { asleep } from './shell.svelte'
import { offering } from './todo'

/** Ce qui vient après une tournée finie. `done` : ce qui l'est. */
export interface After { done: string; name: string; icon: IconName; run: () => Promise<unknown> }
const open = (id: ModuleId, target: string) => backend.invoke('open_on', { id, target })

/** La liste de courses d'abord, sinon la fournée du jour. `null` : rien à enchaîner. */
async function after(kind: 'sell' | 'check', app: AppState): Promise<After | null> {
  const done = said[kind]
  const list = kind === 'sell' && (await backend.invoke<Shopping | null>('craft_shopping'))
  if (list && list.buy.length) return { done, name: 'Faire les courses', icon: 'play', run: async () => { await backend.invoke('round_buy'); await open('craft', 'shopping') } }
  if (!app.settings.panels.ideas.enabled) return null
  const batch = await backend.invoke<Batch | null>('craft_batch', { offering: await offering(app) })
  return batch?.picks.length ? { done, name: 'Fournée du jour', icon: 'craft', run: () => open('ideas', 'batch') } : null
}

/** La tournée en cours, et `next`, la suite une fois celles de cette sorte finies d'elles-mêmes. Fenêtre masquée, la suite est oubliée.
 * Après des courses, la liste la montre déjà. */
export function rounds(kind: 'sell' | 'check', app: () => AppState) {
  let round = $state.raw<Round | null>(null)
  let next = $state.raw<After | null>(null)
  let stopped = false
  $effect(() => { if (asleep()) next = null })
  return {
    get round() { return round },
    get next() { return next },
    /** Le joueur l'arrête : rien ne s'enchaîne. */
    stop: () => { stopped = true },
    async follow(r: Round | null) {
      const before = round
      if (r) next = null
      else if (before?.kind === kind && !stopped) {
        // Demandée avant de changer d'écran : rien ne s'ajoute ensuite.
        const then = await after(kind, app()).catch(() => null)
        // Une autre est partie entre-temps.
        if (round !== before) return
        next = then
      }
      ;[round, stopped] = [r, false]
    },
  }
}
