import type { Leg } from '../workshop'
import { kamas } from './format'

const about = (l: Leg) => (l.estimated ? '≈ ' : '')
/** « 1 × 100 à 4 200, 2 × 10 à 480, 4 à 60 ». */
export const piles = (l: Leg) => l.lots.map((p) => `${kamas(p.count)}${p.size > 1 ? ` × ${kamas(p.size)}` : ''}${p.price === null ? '' : ` à ${about(l)}${kamas(p.price)}`}`).join(', ')
export const worth = (l: Leg) => (l.total === null ? 'prix ?' : `${about(l)}${kamas(l.total)}`)
