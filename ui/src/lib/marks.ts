import type { IconName } from './icons'

/** D'où vient un bénéfice : partout le même mot et le même dessin. */
export const outlets = { sell: { icon: 'sell', name: 'Vends' }, crush: { icon: 'crush', name: 'Brise' } } as const satisfies Record<string, { icon: IconName; name: string }>
/** Bénéfices connus d'un craft, le meilleur d'abord. */
export const gains = (profit: number | null | undefined, crush: number | null | undefined) =>
  ([['sell', profit], ['crush', crush]] as const).flatMap(([way, gain]) => (gain == null ? [] : [{ ...outlets[way], way, gain }])).sort((a, b) => b.gain - a.gain)

/** Petit dessin à la place d'une phrase, avec son explication au survol. */
export interface Mark { icon: IconName; text: string }
export const old = (on: boolean): Mark | false => on && { icon: 'timers', text: 'Prix anciens' }
export const other = (on: boolean): Mark | false => on && { icon: 'share', text: 'Vu par un autre joueur' }
