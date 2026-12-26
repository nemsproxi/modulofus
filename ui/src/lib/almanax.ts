import type { AppState } from '../api'
import type { Purse } from '../workshop'
import type { Desk } from './desk'

/** Jour de l'Almanax : il change à minuit, heure de Paris, où que soit le joueur. */
export const almanaxDay = (d: Date) => new Intl.DateTimeFormat('sv-SE', { timeZone: 'Europe/Paris' }).format(d)

export interface Need { need: number; stock: number; missing: number }

/** Ce qu'il faut chaque jour pour `heads` personnages. Le stock sert une seule fois, aux jours les plus proches d'abord. */
export function needs(days: { item: number; quantity: number; heads: number }[], stock: Record<string, number>): Need[] {
  const rest = { ...stock }
  return days.map(({ item, quantity, heads }) => {
    const need = quantity * heads
    const used = Math.min(need, rest[item] ?? 0)
    rest[item] = (rest[item] ?? 0) - used
    return { need, stock: used, missing: need - used }
  })
}

/** Qui peut faire l'offrande : personnages connectés, puis ceux déjà rencontrés. `team` : sans ceux que le joueur a écartés.
 * `done` : ceux qui l'ont faite ce jour-là. */
export function crew(app: AppState, desk: Partial<Desk> | null | undefined, purse: Partial<Purse> | null | undefined, today: string) {
  const seen = [...Object.keys(desk?.captures ?? {}), ...(purse?.hands ?? []).map((h) => h.name)]
  const names = [...new Set([...app.accounts.flatMap((a) => a.name ?? []), ...app.settings.order, ...seen])].filter(Boolean)
  const team = names.filter((n) => !desk?.almanax?.away.includes(n))
  return { names, team, done: new Set(desk?.almanax?.day === today ? team.filter((n) => desk!.almanax!.done.includes(n)) : []) }
}
