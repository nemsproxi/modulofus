import type { Fair } from '../workshop'
import { ago, kamas } from './format'

/** « 45 000, 12 000, vu il y a 2 h » : ce que valent les jets de ses exemplaires. Vide : rien à en dire. */
export function jets(list: Fair[] | null | undefined): string {
  if (!list?.length) return ''
  const prices = list.flatMap((f) => (f.price === null ? [] : [kamas(f.price)]))
  if (!prices.length && list.some((f) => f.better || !f.worse)) return ''
  const what = prices.length ? prices.slice(0, 3).join(', ') : 'aucun aussi bon en vente'
  return `${what}, vu ${ago(Math.min(...list.map((f) => f.at)))}`
}
/** « 3 annonces aussi bonnes, 12 moins bonnes ». */
export const rivals = (f: Fair) => `${kamas(f.better)} ${f.better > 1 ? 'annonces aussi bonnes' : 'annonce aussi bonne'}, ${kamas(f.worse)} ${f.worse > 1 ? 'moins bonnes' : 'moins bonne'}`
