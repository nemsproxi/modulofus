import type { AwayView } from '../workshop'

/** Bilans d'absence déjà passés sous les yeux du joueur, retenus pour la barre. */
const KEY = 'absences-vues'
const last = () => { try { return Number(localStorage.getItem(KEY)) || 0 } catch { return 0 } }
export const unseen = (view: AwayView | null | undefined) => (view?.list ?? []).filter((b) => b.until > last()).length
export function seen(view: AwayView) {
  try { localStorage.setItem(KEY, String(Math.max(last(), ...view.list.map((b) => b.until)))) } catch { /* sans gravité */ }
}
