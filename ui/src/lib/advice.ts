import type { Copied } from '../workshop'
import { kamas } from './format'
import type { IconName } from './icons'

/** Prix copié, s'il y en a un. */
export function priceOf(c: Copied): number | null {
  const a = c.advice
  if (!a || typeof a !== 'object') return null
  return 'put' in a ? a.put : 'low' in a ? a.low : 'high' in a ? a.high : 'blind' in a ? a.blind : 'alone' in a ? a.alone : null
}
/** Prix copié, mais à regarder avant de coller. Ce qui peut coûter le plus passe d'abord : de beaux jets bradés, puis un prix trop bas. */
export function doubtful(c: Copied): string {
  if (c.fair?.price) return `Jets égaux : ${kamas(c.fair.price)}`
  // Déjà le moins cher : c'est son propre prix.
  if (c.equipment && priceOf(c) !== null && c.standing !== 'best') return 'Regarde ses jets'
  const a = c.advice
  if (!a || typeof a !== 'object') return ''
  return 'low' in a ? 'Bien sous le prix moyen' : 'high' in a ? 'Bien au-dessus du prix moyen' : 'blind' in a ? 'Prix moyen inconnu' : 'alone' in a ? 'Personne n\'en vend, estimé' : ''
}
export const lotOf = (c: Copied) => (c.lot === null ? 'quantité pas lue' : c.lot === 1 ? "à l'unité" : `lot de ${kamas(c.lot)}`)
/** Pourquoi rien n'a été copié. */
export function whyNot(c: Copied): string {
  if (c.unknown) return 'Objet pas reconnu'
  if (c.advice === null) return 'Quantité pas lue'
  if (c.advice === 'noOffer') return 'Personne n\'en vend, prix inconnu'
  if (c.advice === 'unread') return 'Prix pas lisible'
  if ('unchecked' in c.advice) return `${kamas(c.advice.unchecked)} ? Prix moyen inconnu`
  if ('tooHigh' in c.advice) return `${kamas(c.lowest ?? c.advice.tooHigh)}, anormalement haut`
  return 'tooLow' in c.advice ? `${kamas(c.lowest ?? c.advice.tooLow)}, anormalement bas` : ''
}
/** La même raison en deux lignes, pour la souris. */
export function missed(c: Copied): [big: string, line: string] {
  if (c.unknown) return ['Objet pas reconnu', c.name]
  const a = c.advice
  if (a && typeof a === 'object') {
    const seen = (n: number) => `${kamas(c.lowest ?? n)}, pas copié`
    if ('unchecked' in a) return ['Prix moyen inconnu', seen(a.unchecked)]
    if ('tooHigh' in a) return ['Bien trop haut', seen(a.tooHigh)]
    if ('tooLow' in a) return ['Bien trop bas', seen(a.tooLow)]
  }
  return [a === 'noOffer' ? "Personne n'en vend" : a === 'unread' ? 'Prix pas lisible' : 'Quantité pas lue', 'Rien de copié']
}
const compact = new Intl.NumberFormat('fr-FR', { notation: 'compact', maximumFractionDigits: 1 })
const brief = (n: number) => (n < 100_000 ? kamas(n) : compact.format(n))
/** Le même lot est déjà en vente : une ligne courte pour la souris, une phrase pour la fenêtre. */
export function resale(c: Copied): { short: string; long: string } | null {
  if (!c.standing) return null
  if (c.standing === 'best') return { short: 'Tu es le moins cher', long: 'Tu es déjà le moins cher : rien à changer' }
  const { mine, gap, fee, days, wait } = c.standing.behind
  const tax = `taxe ${brief(fee)}`
  if (wait) return { short: `Attends : écart ${brief(gap)}, ${tax}`, long: `Le tien est à ${kamas(mine)}, ${kamas(gap)} de trop. Changer coûte ${kamas(fee)} de taxe : attends ton tour` }
  // Écart plus petit que la taxe, mais le lot ne part pas.
  if (gap < fee) return { short: `Invendu depuis ${days} j, ${tax}`, long: `Le tien, à ${kamas(mine)}, ne part pas depuis ${days} jours. À changer, taxe ${kamas(fee)}` }
  return { short: `À changer, ${tax}`, long: `Le tien est à ${kamas(mine)}, ${kamas(gap)} de trop. À changer, taxe ${kamas(fee)}` }
}
/** Déjà en vente, et rien à y gagner : coller par habitude ferait payer la taxe. Un prix à regarder passe avant, sauf s'il est
 * seulement trop haut. */
export function hold(c: Copied): { icon: IconName; big: string; count: string; line: string } | null {
  const price = priceOf(c)
  if (!c.standing || price === null || c.fair?.price || doubtful(c) && !(c.advice && typeof c.advice === 'object' && 'high' in c.advice)) return null
  if (c.standing === 'best') return { icon: 'equal', big: 'Rien à changer', count: '', line: `Tu es le moins cher : ${kamas(price)}` }
  const { gap, fee, wait } = c.standing.behind
  return wait ? { icon: 'timers', big: 'Attends', count: kamas(price), line: `écart ${brief(gap)}, taxe ${brief(fee)}` } : null
}
