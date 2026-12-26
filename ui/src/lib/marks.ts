import type { IconName } from './icons'

/** Petit dessin à la place d'une phrase, avec son explication au survol. */
export interface Mark { icon: IconName; text: string }
export const old = (on: boolean): Mark | false => on && { icon: 'timers', text: 'Prix anciens' }
export const other = (on: boolean): Mark | false => on && { icon: 'share', text: 'Vu par un autre joueur' }
