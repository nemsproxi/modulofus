// Sans la liste des lieux, qui est lourde : ce fichier sert dans toutes les fenêtres.

export interface Place {
  kind: string; name: string; x: number; y: number; zone: string; world: string; level: number
  /** Lieu ajouté par le joueur. */
  id?: number
}
/** Minuscules sans accents, pour comparer des noms. */
export const fold = (text: string) =>
  text.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/œ/g, 'oe').replace(/[^a-z0-9]+/g, ' ').trim()

/** Autre monde : ses coordonnées existent aussi sur la carte principale, la commande y mènerait ailleurs. */
export const elsewhere = (p: Place) => (p.world === '' || p.world === 'intérieur' ? '' : p.world)
export const MINE = 'Mes lieux'

/** « -12,5 », « [-12, 5] » ou une commande « /travel -12 5 » collée. `null` : illisible. */
export function parsePosition(text: string): [number, number] | null {
  const t = text.replace(/[−–]/g, '-').replace(/^\s*\/travel\s+/i, '').replace(/[[\]()]/g, ' ').trim()
  const m = /^(-?\d{1,3})(?:\s*[,;]\s*|\s+)(-?\d{1,3})$/.exec(t)
  return m && [Number(m[1]), Number(m[2])]
}

/** Commande vers une position. `world` : autre monde, où il faut déjà se trouver. */
export const spot = (x: number, y: number, world = ''): Place => ({ kind: '', name: '', x, y, zone: '', world, level: 0 })

/** Le joueur préfère « -12 5 » à « -12,5 ». */
export function spaced(): boolean {
  try { return localStorage.getItem('travel-space') === '1' } catch { return false }
}
export const travel = (p: Place, space: boolean) => `/travel ${p.x}${space ? ' ' : ','}${p.y}`
/** Commande à coller dans le chat. Depuis Dofus 3.8, elle prend les zaaps toute seule. */
export const command = (p: Place) => travel(p, spaced())
