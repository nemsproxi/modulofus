import type { Copied } from '../workshop'
import { kamas } from './format'

export const priceOf = (c: Copied) => (c.advice && typeof c.advice === 'object' && 'put' in c.advice ? c.advice.put : null)
export const lotOf = (c: Copied) => (c.lot === null ? 'quantité pas lue' : c.lot === 1 ? "à l'unité" : `lot de ${kamas(c.lot)}`)
/** Pourquoi rien n'a été copié. */
export function whyNot(c: Copied): string {
  if (c.advice === null) return 'Quantité pas lue avec certitude'
  if (c.advice === 'noOffer') return 'Personne n\'en vend dans cette quantité'
  if (c.advice === 'noAverage') return 'Prix moyen inconnu'
  if (c.advice === 'unread') return 'Le moins cher de cette quantité ne se lit pas'
  if ('tooHigh' in c.advice) return `Le moins cher, ${kamas(c.lowest ?? c.advice.tooHigh)}, est anormalement haut`
  return 'tooLow' in c.advice ? `Le moins cher, ${kamas(c.lowest ?? c.advice.tooLow)}, est anormalement bas` : ''
}
const compact = new Intl.NumberFormat('fr-FR', { notation: 'compact', maximumFractionDigits: 1 })
const brief = (n: number) => (n < 100_000 ? kamas(n) : compact.format(n))
/** Le même lot est déjà en vente : une ligne courte pour la souris, une phrase pour la fenêtre. */
export function resale(c: Copied): { short: string; long: string } | null {
  if (!c.standing) return null
  if (c.standing === 'best') return { short: 'Tu es déjà le moins cher', long: 'Tu es déjà le moins cher : rien à changer' }
  const { mine, gap, fee, days, wait } = c.standing.behind
  const tax = `taxe ${brief(fee)}`
  if (wait) return { short: `Attends : écart ${brief(gap)}, ${tax}`, long: `Le tien est à ${kamas(mine)}, ${kamas(gap)} de trop. Changer coûte ${kamas(fee)} de taxe : attends ton tour` }
  // Écart plus petit que la taxe, mais le lot ne part pas.
  if (gap < fee) return { short: `Invendu depuis ${days} j, ${tax}`, long: `Le tien, à ${kamas(mine)}, ne part pas depuis ${days} jours. À changer, taxe ${kamas(fee)}` }
  return { short: `À changer, ${tax}`, long: `Le tien est à ${kamas(mine)}, ${kamas(gap)} de trop. À changer, taxe ${kamas(fee)}` }
}
