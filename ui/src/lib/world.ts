import data from '../data/lieux.json'

export interface Place {
  kind: string; name: string; x: number; y: number; zone: string; world: string; level: number
  /** Lieu ajouté par le joueur. */
  id?: number
}
type Row = [number, string, number, number, string, string, number]

export const kinds = data.kinds
export const places: Place[] = (data.places as Row[]).map(([kind, name, x, y, zone, world, level]) => ({
  kind: kinds[kind], name, x, y, zone, world, level,
}))

/** Minuscules sans accents, pour comparer des noms. */
export const fold = (text: string) =>
  text.toLowerCase().normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/œ/g, 'oe').replace(/[^a-z0-9]+/g, ' ').trim()

export const key = (p: Place) => `${p.kind}|${p.name}|${p.x}|${p.y}|${p.world}`

/** Un même lieu en plein air et à l'intérieur : seul le plein air est gardé, la commande est la même. */
const outdoor = new Set(places.filter((p) => p.world === '').map((p) => `${p.kind}|${p.name}|${p.x}|${p.y}`))
const seen = new Set<string>()
const index = places
  // Un même lieu à cheval sur deux zones n'a qu'une ligne : la commande est identique.
  .filter((p) => !seen.has(key(p)) && seen.add(key(p)))
  .filter((p) => p.world !== 'intérieur' || !outdoor.has(`${p.kind}|${p.name}|${p.x}|${p.y}`))
  .map((place) => ({ place, name: fold(place.name), all: fold(`${place.name} ${place.zone} ${place.kind}`) }))

/** Nom exact, puis zaaps, débuts de nom, noms, et enfin zones. */
export function search(text: string, kind = '', limit = 40): Place[] {
  const query = fold(text)
  if (!query && !kind) return []
  const words = query.split(' ')
  const rank = (e: (typeof index)[number]) =>
    e.name === query ? 0 : !e.name.includes(words[0]) ? 4 : e.place.kind === 'Zaap' ? 1 : e.name.startsWith(query) ? 2 : 3
  return index
    .filter((e) => (!kind || e.place.kind === kind) && words.every((w) => e.all.includes(w)))
    .map((e) => ({ e, r: rank(e) }))
    .sort((a, b) => a.r - b.r || a.e.name.localeCompare(b.e.name) || Number(a.e.place.world !== '') - Number(b.e.place.world !== ''))
    .slice(0, limit)
    .map(({ e }) => e.place)
}

export const byKey = new Map(places.map((p) => [key(p), p]))
/** Autre monde : ses coordonnées existent aussi sur la carte principale, la commande y mènerait ailleurs. */
export const elsewhere = (p: Place) => (p.world === '' || p.world === 'intérieur' ? '' : p.world)
export const MINE = 'Mes lieux'

/** « -12,5 », « [-12, 5] » ou une commande « /travel -12 5 » collée. `null` : illisible. */
export function parsePosition(text: string): [number, number] | null {
  const t = text.replace(/[−–]/g, '-').replace(/^\s*\/travel\s+/i, '').replace(/[[\]()]/g, ' ').trim()
  const m = /^(-?\d{1,3})(?:\s*[,;]\s*|\s+)(-?\d{1,3})$/.exec(t)
  return m && [Number(m[1]), Number(m[2])]
}

/** Ce qu'un clic copie. */
export const modes = [
  { id: 'travel', name: '/travel', hops: 0 },
  { id: 'zaap', name: 'Zaap, puis /travel', hops: 1 },
  { id: 'zaap2', name: 'Zaap doublé, puis /travel', hops: 2 },
  { id: 'zaap3', name: 'Zaap triplé, puis /travel', hops: 3 },
]

/** Le zaap est répété pour laisser à la carte le temps de se charger. */
export function route(p: Place, space: boolean, hops: number, advised?: { x: number; y: number }): string {
  const zaap = hops && !elsewhere(p) ? advised ?? (p.kind === 'Zaap' ? p : nearestZaap(p)?.zaap) : undefined
  if (!zaap) return travel(p, space)
  const hop = `/zaap ${zaap.x}${space ? ' ' : ','}${zaap.y}`
  if (zaap.x === p.x && zaap.y === p.y) return hop
  return [...Array<string>(hops).fill(hop), travel(p, space)].join(';')
}

/** Commande vers une position. `world` : autre monde, où il faut déjà se trouver. */
export const spot = (x: number, y: number, world = ''): Place => ({ kind: '', name: '', x, y, zone: '', world, level: 0 })

export function copyChoice(): { space: boolean; mode: string } {
  const read = (k: string) => { try { return localStorage.getItem(k) } catch { return null } }
  return { space: read('travel-space') === '1', mode: read('travel-mode') ?? 'travel' }
}
export const hopsOf = (mode: string) => modes.find((m) => m.id === mode)?.hops ?? 0

export const travel = (p: Place, space: boolean) => `/travel ${p.x}${space ? ' ' : ','}${p.y}`

/** À vol d'oiseau : le chemin réel peut être plus long. L'intérieur d'un bâtiment partage la carte principale. */
export function nearestZaap(p: Place): { zaap: Place; distance: number } | null {
  const world = p.world === 'intérieur' ? '' : p.world
  let best: { zaap: Place; distance: number } | null = null
  for (const zaap of places) {
    if (zaap.kind !== 'Zaap' || (zaap.world === 'intérieur' ? '' : zaap.world) !== world) continue
    const distance = Math.abs(zaap.x - p.x) + Math.abs(zaap.y - p.y)
    if (!best || distance < best.distance) best = { zaap, distance }
  }
  return best
}
