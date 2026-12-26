import data from '../data/lieux.json'
import { fold, type Place } from './place'

export * from './place'

type Row = [number, string, number, number, string, string, number]

export const kinds = data.kinds
export const places: Place[] = (data.places as Row[]).map(([kind, name, x, y, zone, world, level]) => ({
  kind: kinds[kind], name, x, y, zone, world, level,
}))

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
