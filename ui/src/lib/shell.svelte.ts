import { getContext, setContext } from 'svelte'
import type { ModuleId } from '../api'

/** Largeurs, en points. Les mêmes que dans `panels.rs`. */
export const BAR = 48
export const FOLDED = 38
export const DRAWER = 344
export const widthOf = (label: string) => (label === 'launcher' ? BAR : label === 'palette' ? 640 : label === 'windows' ? 320 : 364)

/** `width` : largeur demandée par le contenu, tiroir ouvert ou fenêtre repliée. `null` : celle de départ.
 * `called` : une autre fenêtre veut montrer quelque chose ici, même si celle-ci est repliée.
 * `hidden`, `folded` : rien de cette fenêtre n'est sous les yeux du joueur. */
export const shell = $state<{ width: number | null; called: boolean; hidden: boolean; folded: boolean }>({ width: null, called: false, hidden: false, folded: false })
export const asleep = () => shell.hidden || shell.folded

/** Module affiché ici. `embedded` : dans les réglages, sans cadre autour. */
export interface Place { id: ModuleId; embedded: boolean; select?: (id: ModuleId) => void }
const KEY = 'module'
export const setPlace = (place: Place) => setContext(KEY, place)
export const getPlace = () => getContext<Place | undefined>(KEY)
