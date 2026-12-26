import type { Demand } from '../workshop'
import { kamas, plural } from './format'

const span = (s: number) => (s < 3600 ? 'une heure' : s < 86_400 ? `${Math.ceil(s / 3600)}\u00a0h` : plural(Math.ceil(s / 86_400), 'jour'))
const per = (d: Demand) => (d.lot > 1 ? ` par ${kamas(d.lot)}` : '')

/** Est-ce que ça part ? Une ligne courte, ou rien tant qu'on ne sait pas. */
export function sells(d: Demand | null | undefined): string | null {
  if (!d || d.verdict === 'unsure') return null
  const how = d.verdict === 'quick' ? 'Part vite' : d.verdict === 'steady' ? 'Se vend' : d.half === null ? 'Se vend mal' : 'Se vend lentement'
  const failed = d.unsold + d.waiting
  const time = d.half === null ? '' : `, la moitié en moins de ${span(d.half)}`
  return `${how}${per(d)} : ${d.sold ? plural(d.sold, 'vendu') : 'aucun vendu'}${failed ? `, ${plural(failed, 'invendu')}` : ''}${time}`
}
/** Pareil, ou pourquoi on ne sait pas. */
export const sellsOrNot = (d: Demand | null) =>
  sells(d) ?? (d ? `${d.sold ? plural(d.sold, 'vendu') : plural(d.unsold + d.waiting, 'invendu')}${per(d)} en 3 mois : ${d.sold < 3 ? 'trop peu pour dire si ça part vite' : 'délai inconnu'}`
    : "Pas vendu par toi depuis 3 mois : impossible de dire si ça part vite")
/** Une étiquette de deux mots, seulement quand il faut se méfier. */
export const slow = (d: Demand | null | undefined) => d?.verdict === 'slow' && 'part mal'
/** Pareil que `sells`, en deux mots : le détail est au survol. */
export const pace = (d: Demand | null | undefined) => sells(d)?.split(' : ')[0] ?? ''
