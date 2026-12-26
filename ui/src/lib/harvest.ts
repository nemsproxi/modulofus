import data from '../data/recolte.json'

export interface Stop { x: number; y: number; world: string; count: number }
export interface Resource { id: number; name: string; job: string; level: number }
type Row = [number, string, string, number, [number, number, number, number, number][], number]

const rows = data.resources as unknown as Row[]
export const resources: Resource[] = rows.map(([id, name, job, level]) => ({ id, name, job, level }))
export const jobs = [...new Set(resources.map((r) => r.job))]
const spots = new Map(rows.map((r) => [r[0], r[4]]))
/** Poissons d'une même taille : ils sortent des mêmes bancs. */
const shared = new Map(rows.map((r) => [r[0], r[5]]))

export interface Field { key: string; name: string; world: string; stops: Stop[]; count: number }

/** Zones où poussent ces ressources, la plus fournie d'abord. */
export function fields(ids: Iterable<number>): Field[] {
  const found = new Map<string, Map<string, Stop>>()
  const counted = new Set<string>()
  for (const id of ids) {
    const shoal = shared.get(id)
    // Deux cartes peuvent partager leur position : un poisson ne s'écarte que devant un autre.
    const mine: string[] = []
    for (const [zone, x, y, count, w] of spots.get(id) ?? []) {
      const world = data.worlds[w]
      const place = `${shoal}|${zone}|${w}|${x},${y}|${count}`
      if (shoal && counted.has(place)) continue
      mine.push(place)
      const key = `${zone}|${w}`
      const stops = found.get(key) ?? found.set(key, new Map()).get(key)!
      const stop = stops.get(`${x},${y}`)
      if (stop) stop.count += count
      else stops.set(`${x},${y}`, { x, y, world, count })
    }
    mine.forEach((p) => counted.add(p))
  }
  return [...found].map(([key, stops]) => {
    const list = [...stops.values()]
    return { key, name: data.zones[Number(key.split('|')[0])], world: list[0].world, stops: list, count: list.reduce((s, p) => s + p.count, 0) }
  }).sort((a, b) => b.count - a.count || a.name.localeCompare(b.name))
}

/** Première carte du circuit le plus fourni en cette ressource. Le même que dans Récolte, qui retient le nombre de cartes. */
export function departure(id: number): Stop | null {
  let most = 30
  try { most = JSON.parse(localStorage.getItem('harvest') ?? '{}').most ?? most } catch { /* celui de départ */ }
  const [best] = fields([id])
  return best ? (circuit(best.stops, most)[0] ?? null) : null
}

/** Valeur d'un tour à une ressource par récolte. Un banc partagé vaut son poisson choisi le moins cher : rien ne dit lequel sort. */
export function fieldWorth(ids: Iterable<number>, key: string, loop: Stop[], prices: Map<number, number>): { value: number; unknown: number } {
  const kept = new Set(loop.map((p) => `${p.x},${p.y}`))
  const groups = new Map<number, number[]>()
  for (const id of ids) {
    const group = shared.get(id) || -id
    groups.set(group, [...(groups.get(group) ?? []), id])
  }
  let [value, unknown] = [0, 0]
  for (const members of groups.values()) {
    const here = members.filter((id) => (spots.get(id) ?? []).some(([zone, , , , w]) => `${zone}|${w}` === key))
    if (!here.length) continue
    const known = here.flatMap((id) => prices.get(id) ?? [])
    unknown += here.length - known.length
    if (!known.length) continue
    const count = (spots.get(here[0]) ?? []).filter(([zone, x, y, , w]) => `${zone}|${w}` === key && kept.has(`${x},${y}`)).reduce((s, p) => s + p[3], 0)
    value += count * Math.min(...known)
  }
  return { value: Math.round(value), unknown }
}

const gap = (a: Stop, b: Stop) => Math.abs(a.x - b.x) + Math.abs(a.y - b.y)
/** Cartes à parcourir pour faire la boucle. */
export const length = (loop: Stop[]) => (loop.length < 2 ? 0 : loop.reduce((s, p, i) => s + gap(p, loop[(i + 1) % loop.length]), 0))

/** Boucle courte qui passe par les cartes les plus fournies. Les distances sont comptées en cartes, sans les murs. */
export function circuit(stops: Stop[], most: number): Stop[] {
  let loop = order([...stops].sort((a, b) => b.count - a.count || a.y - b.y || a.x - b.x).slice(0, most))
  // Une carte isolée qui rapporte bien moins par déplacement que le reste ne vaut pas son détour.
  while (loop.length > 3) {
    const pace = loop.reduce((s, p) => s + p.count, 0) / length(loop)
    const poor = loop.map((p, i) => {
      const [before, after] = [loop[(i || loop.length) - 1], loop[(i + 1) % loop.length]]
      return { p, detour: gap(before, p) + gap(p, after) - gap(before, after) }
    }).filter((d) => d.detour > 4 && d.p.count / d.detour < pace / 2).sort((a, b) => a.p.count / a.detour - b.p.count / b.detour)[0]
    if (!poor) break
    loop = order(loop.filter((p) => p !== poor.p))
  }
  return loop
}

function order(left: Stop[]): Stop[] {
  if (!left.length) return []
  const loop = [left.shift()!]
  while (left.length) {
    const from = loop[loop.length - 1]
    let next = 0
    left.forEach((p, i) => { if (gap(from, p) < gap(from, left[next])) next = i })
    loop.push(...left.splice(next, 1))
  }
  // Deux trajets qui se croisent sont décroisés tant que la boucle raccourcit.
  for (let better = true; better; ) {
    better = false
    for (let i = 0; i < loop.length - 1; i++) {
      for (let j = i + 1; j < loop.length; j++) {
        const [a, b, c, d] = [loop[i], loop[i + 1], loop[j], loop[(j + 1) % loop.length]]
        if (gap(a, c) + gap(b, d) < gap(a, b) + gap(c, d)) {
          loop.splice(i + 1, j - i, ...loop.slice(i + 1, j + 1).reverse())
          better = true
        }
      }
    }
  }
  return loop
}
