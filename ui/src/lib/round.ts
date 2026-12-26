import type { Leg, Round } from '../workshop'
import { kamas } from './format'

export const said: Record<Round['kind'], string> = { buy: 'Courses finies', sell: 'Ventes finies', check: 'Prix revus' }
const about = (l: Leg) => (l.estimated ? '≈ ' : '')
/** « 3 × 10 » : ce qu'il faut prendre, sans le prix. */
export const take = (l: Leg, { size, count }: Leg['lots'][number], alone = false) =>
  size > 1 ? `${kamas(count)} × ${kamas(size)}` : l.lots.length > 1 || alone ? `${kamas(count)} à l'unité` : "à l'unité"
function pile(l: Leg, { size, count, price }: Leg['lots'][number], alone: boolean): string {
  if (price !== null) return `${kamas(count)}${size > 1 ? ` × ${kamas(size)}` : ''} à ${about(l)}${kamas(price)}`
  return take(l, { size, count, price }, alone)
}
/** « 1 × 100 à 4 200, 2 × 10 à 480, 4 à 60 ». Sans prix : « 1 × 100, 4 à l'unité ». `alone` : la quantité n'est écrite nulle part ailleurs. */
export const piles = (l: Leg, alone = false) => l.lots.map((p) => pile(l, p, alone)).join(', ')
/** Ce qu'il reste à dépenser, ou à gagner. Un prix manque : « plus de ». */
export function left(legs: Leg[]): string {
  const sum = legs.reduce((n, l) => n + (l.total ?? 0), 0)
  if (!sum) return ''
  return `${legs.some((l) => l.total === null) ? 'plus de ' : legs.some((l) => l.estimated) ? '≈ ' : ''}${kamas(sum)}`
}
export const worth = (l: Leg) => (l.total === null ? 'prix ?' : `${about(l)}${kamas(l.total)}`)
