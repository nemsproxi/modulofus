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
