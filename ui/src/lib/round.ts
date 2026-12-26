import type { Leg } from '../workshop'
import { kamas } from './format'

const about = (l: Leg) => (l.estimated ? '≈ ' : '')
function pile(l: Leg, { size, count, price }: Leg['lots'][number]): string {
  if (price !== null) return `${kamas(count)}${size > 1 ? ` × ${kamas(size)}` : ''} à ${about(l)}${kamas(price)}`
  if (size > 1) return `${kamas(count)} × ${kamas(size)}`
  return l.lots.length > 1 ? `${kamas(count)} à l'unité` : "à l'unité"
}
/** « 1 × 100 à 4 200, 2 × 10 à 480, 4 à 60 ». Sans prix : « 1 × 100, 4 à l'unité ». */
export const piles = (l: Leg) => l.lots.map((p) => pile(l, p)).join(', ')
export const worth = (l: Leg) => (l.total === null ? 'prix ?' : `${about(l)}${kamas(l.total)}`)
