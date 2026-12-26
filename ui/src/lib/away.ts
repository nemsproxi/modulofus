import type { AwayView } from '../workshop'

/** Date du dernier bilan d'absence passé sous les yeux du joueur, par personnage, retenue pour la barre. */
const KEY = 'absences-vues'
function last(): Record<string, number> {
  try { const seen = JSON.parse(localStorage.getItem(KEY) ?? '{}'); return typeof seen === 'object' && seen ? seen : {} } catch { return {} }
}
export function unseen(view: AwayView | null | undefined) {
  const seen = last()
  return (view?.list ?? []).filter((b) => b.until > (seen[b.name] ?? 0)).length
}
export function seen(view: AwayView) {
  const all = last()
  for (const b of view.list) all[b.name] = Math.max(all[b.name] ?? 0, b.until)
  try { localStorage.setItem(KEY, JSON.stringify(all)) } catch { /* sans gravité */ }
}
