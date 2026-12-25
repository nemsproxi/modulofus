import type { Copied } from '../workshop'
import { kamas } from './format'

export const priceOf = (c: Copied) => (c.advice && typeof c.advice === 'object' && 'put' in c.advice ? c.advice.put : null)
export const lotOf = (c: Copied) => (c.lot === null ? 'quantité pas lue' : c.lot === 1 ? "à l'unité" : `lot de ${kamas(c.lot)}`)
/** Pourquoi rien n'a été copié. */
export function whyNot(c: Copied): string {
  if (c.advice === null) return 'Quantité pas lue avec certitude'
  if (c.advice === 'noOffer') return 'Personne n\'en vend dans cette quantité'
  if (c.advice === 'noAverage') return 'Prix moyen inconnu'
  return 'tooLow' in c.advice ? `Le moins cher, ${kamas(c.lowest ?? c.advice.tooLow)}, est anormalement bas` : ''
}
