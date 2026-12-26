import { invoke as tauriInvoke } from '@tauri-apps/api/core'

export type ModuleId = 'windows' | 'craft' | 'jobs' | 'ganymede' | 'notes' | 'timers' | 'travel' | 'almanax' | 'loot' | 'session' | 'trades' | 'search' | 'screen' | 'network' | 'crush' | 'ideas' | 'dungeons' | 'quests' | 'harvest' | 'deals' | 'hunt' | 'share' | 'sell' | 'stock'
export type MouseButton = 'left' | 'right' | 'middle' | 'x1' | 'x2'
export type Trigger = { mouse: MouseButton } | { key: { vk: number; ctrl: boolean; alt: boolean; shift: boolean } }
export type Action = 'next' | 'previous' | 'stopRepeat' | 'first' | 'back' | 'nextAlert' | 'search' | { account: string }
export type ClickMethod = 'background' | 'foreground'
export interface PanelState { enabled: boolean; visible: boolean; pinned: boolean }
export interface Settings {
  launcher: PanelState
  panels: Record<ModuleId, PanelState>
  bindings: [Trigger, Action][]
  order: string[]
  /** Personnages déjà choisis une fois. */
  remembered?: string[]
  repeat_unchecked: string[]
  click_method: ClickMethod
  companion: { pinned: boolean; auto: boolean | null }
  auto_update: boolean
  theme: string
  /** Petite fenêtre de prix au survol d'un objet. */
  glance: boolean
  /** Copie le prix à mettre à chaque objet choisi dans l'onglet Vente, avec une alerte sous `price_floor` % du prix moyen. */
  copy_price: boolean
  price_floor: number
}
export interface Account {
  id: number; name: string | null; minimized: boolean; active: boolean; checked: boolean; sameShape: boolean
  /** Rang dans la file d'alertes. */
  alert: number | null
}
export interface Candidate { id: number; title: string; name: string | null; process: string; suggested: boolean }
export type Update =
  | { status: 'unknown' | 'checking' | 'upToDate' }
  | { status: 'available' | 'downloading' | 'installing'; version: string }
  | { status: 'ready'; version: string; failedBefore: boolean }
  | { status: 'failed'; reason: string }
export interface AppState {
  settings: Settings; accounts: Account[]; repeat: boolean; needsAdmin: boolean; warning: string | null
  companionOpen: boolean
  choosing: boolean; candidates: Candidate[]; newWindows: number
  alarms: string[]
  version: string; update: Update; whatsNew: string | null
  /** Version du jeu, si elle est plus récente que nos données. */
  newerGame: string | null; canUndoArrange: boolean
}

/** Hors de Tauri (tests, aperçu dans un navigateur), les commandes ne font rien. */
export const inTauri = '__TAURI_INTERNALS__' in window

/** Réponses attendues du moteur. Un raccourci attend le joueur, pas le moteur. */
export const pending = { count: 0, changed: () => {} }
const QUIET = ['fit', 'capture_trigger']

/** Demandes sans réponse, et de quoi les abandonner. */
const waiting = new Set<(why: string) => void>()
/** Une erreur a arrêté le moteur en route : la demande touchée ne répondra jamais. Laquelle, rien ne le dit : celles qui
 *  attendent encore un moment après sont abandonnées. */
export function mishap() {
  const old = [...waiting]
  setTimeout(() => old.forEach((drop) => { if (waiting.has(drop)) drop("ModuloFus n'a pas pu répondre. Réessaie.") }), 2000)
}

export const backend = {
  invoke: async <T>(command: string, args?: Record<string, unknown>): Promise<T> => {
    if (!inTauri) return undefined as T
    if (QUIET.includes(command)) return tauriInvoke<T>(command, args)
    const count = (n: number) => { pending.count += n; pending.changed() }
    count(1)
    let drop = (_: string) => {}
    try {
      return await new Promise<T>((done, failed) => {
        waiting.add((drop = failed))
        tauriInvoke<T>(command, args).then(done, failed)
      })
    } finally { waiting.delete(drop); count(-1) }
  },
}

const KEYS: Record<number, string> = {
  8: 'Retour', 9: 'Tab', 13: 'Entrée', 19: 'Pause', 20: 'Verr. maj', 32: 'Espace', 33: 'Page préc.', 34: 'Page suiv.',
  35: 'Fin', 36: 'Début', 37: '←', 38: '↑', 39: '→', 40: '↓', 45: 'Inser', 46: 'Suppr',
  106: 'Pavé *', 107: 'Pavé +', 109: 'Pavé -', 110: 'Pavé .', 111: 'Pavé /', 222: '²',
}
const BUTTONS: Record<MouseButton, string> = {
  left: 'Clic gauche', right: 'Clic droit', middle: 'Molette', x1: 'Souris 4', x2: 'Souris 5',
}

export function triggerName(trigger: Trigger): string {
  if ('mouse' in trigger) return BUTTONS[trigger.mouse]
  const { vk, ctrl, alt, shift } = trigger.key
  let key = KEYS[vk] ?? `Touche ${vk}`
  if (vk >= 112 && vk <= 135) key = `F${vk - 111}`
  else if (vk >= 96 && vk <= 105) key = `Pavé ${vk - 96}`
  else if ((vk >= 48 && vk <= 57) || (vk >= 65 && vk <= 90)) key = String.fromCharCode(vk)
  return [ctrl && 'Ctrl', alt && 'Alt', shift && 'Maj', key].filter(Boolean).join(' + ')
}

export const sameAction = (a: Action, b: Action) => JSON.stringify(a) === JSON.stringify(b)

/** Exemple affiché hors de Tauri. */
export function sample(): AppState {
  const panel = (enabled: boolean): PanelState => ({ enabled, visible: true, pinned: true })
  const account = (id: number, name: string | null, more: Partial<Account> = {}): Account => ({
    id, name, minimized: false, active: false, checked: true, sameShape: true, alert: null, ...more,
  })
  return {
    settings: {
      launcher: panel(true),
      panels: { windows: panel(true), craft: panel(false), jobs: panel(false), ganymede: panel(false), notes: panel(false), timers: panel(false),
        travel: panel(false), almanax: panel(false),
        loot: panel(false), session: panel(false), trades: panel(false), search: panel(false), screen: panel(true), network: panel(false), crush: panel(false), ideas: panel(false), dungeons: panel(false), quests: panel(false), harvest: panel(false), deals: panel(false), hunt: panel(false), share: panel(false), sell: panel(false), stock: panel(false) },
      bindings: [
        [{ mouse: 'x2' }, 'next'],
        [{ mouse: 'x1' }, 'previous'],
        [{ key: { vk: 119, ctrl: false, alt: false, shift: false } }, 'stopRepeat'],
      ],
      order: [], repeat_unchecked: [], click_method: 'background', companion: { pinned: true, auto: false }, auto_update: true, theme: '', glance: true, copy_price: true, price_floor: 70,
    },
    accounts: [account(1, 'Kiwi-Bleu', { active: true }), account(2, 'Prune'), account(3, null)],
    repeat: false, needsAdmin: false, warning: null, companionOpen: false, choosing: false, candidates: [], newWindows: 0, alarms: [], version: '0.1.3', update: { status: 'upToDate' }, whatsNew: null, newerGame: null, canUndoArrange: false,
  }
}
