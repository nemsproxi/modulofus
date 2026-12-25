import data from '../data/sorts.json'

/** Élément, mini, maxi. Éléments : neutre, terre, feu, eau, air, meilleur. */
export type Hit = [number, number, number]
export interface Spell {
  id: number; name: string; pair: number; ap: number; minRange: number; range: number
  /** Lancers possibles sur une même cible dans le tour. */
  casts: number
  crit: number; normal: Hit[]; critical: Hit[]
  /** Boosts donnés au lanceur : genre et valeur. */
  gains: [number, number][]
  /** D'autres dégâts dépendent d'un état et ne sont pas comptés. */
  depends: boolean
}
export interface Stats {
  strength: number; intelligence: number; chance: number; agility: number; power: number
  damage: number; /** Neutre, terre, feu, eau, air. */ element: number[]
  crit: number; critDamage: number; /** Dommages aux sorts, en %. */ spell: number
}
export interface Target { percent: number[]; flat: number[] }
export interface Outfit { account: string; at?: number; level: number; items: number[]; effects: Record<string, number> }

type Grade = [number, number, number, number, number, number, number, number, Hit[], Hit[], number[], number]
type Row = [number, string, number, Grade[]]
const breeds = data.breeds as unknown as [number, string, Row[]][]
const sets = data.sets as unknown as [number[], number[][]][]

export const classes = breeds.map(([id, name]) => ({ id, name }))
const twos = (list: number[]): [number, number][] => Array.from({ length: list.length / 2 }, (_, i) => [list[i * 2], list[i * 2 + 1]])

/** Sorts d'une classe à ce niveau, au meilleur rang connu. */
export function spells(breed: number, level: number): Spell[] {
  return (breeds.find((b) => b[0] === breed)?.[2] ?? []).flatMap(([id, name, pair, grades]) => {
    const grade = grades.filter((g) => g[0] <= level).pop()
    if (!grade) return []
    const [, ap, minRange, range, perTurn, perTarget, wait, crit, normal, critical, gains, depends] = grade
    const casts = Math.min(perTurn || 99, perTarget || 99, wait ? 1 : 99)
    return [{ id, name, pair, ap, minRange, range, casts, crit, normal, critical: critical.length ? critical : normal, gains: twos(gains), depends: depends === 1 }]
  })
}

const zero = (): Stats => ({ strength: 0, intelligence: 0, chance: 0, agility: 0, power: 0, damage: 0, element: [0, 0, 0, 0, 0], crit: 0, critDamage: 0, spell: 0 })
const main = ['strength', 'intelligence', 'chance', 'agility'] as const

/** Points de caractéristique d'un niveau, tous dans une seule ligne, avec un parchemin de 100. */
export function invested(level: number): number {
  let [points, value, price] = [Math.max(0, level - 1) * 5, 0, 1]
  while (points >= price) {
    const step = Math.min(100, Math.floor(points / price))
    value += step
    points -= step * price
    if (step < 100) break
    price += 1
  }
  return value + 100
}

/** Caractéristiques d'après la tenue, ses panoplies, et les points mis dans l'élément le plus fort. */
export function fromOutfit(o: Outfit): { stats: Stats; ap: number } {
  const total: Record<number, number> = {}
  const add = (id: number, n: number) => { total[id] = (total[id] ?? 0) + n }
  for (const [id, n] of Object.entries(o.effects)) add(Number(id), n)
  for (const [items, steps] of sets) {
    const worn = items.filter((i) => o.items.includes(i)).length
    for (const [id, n] of twos(steps[Math.min(worn, steps.length) - 1] ?? [])) add(id, n)
  }
  const of = (plus: number, minus = 0) => (total[plus] ?? 0) - (total[minus] ?? 0)
  const s = zero()
  Object.assign(s, {
    strength: of(118, 157), intelligence: of(126, 155), chance: of(123, 152), agility: of(119, 154), power: of(138, 186),
    damage: of(112), element: [430, 422, 424, 426, 428].map((id) => of(id)), crit: of(115, 171), critDamage: of(418, 419), spell: of(2812),
  })
  const best = main.reduce((a, b) => (s[b] > s[a] ? b : a))
  s[best] += invested(o.level)
  return { stats: s, ap: Math.min(12, (o.level >= 100 ? 7 : 6) + of(111)) }
}

/** Dégâts moyens d'un lancer, coups critiques compris. */
export function damage(spell: Spell, s: Stats, target?: Target): number {
  const by = [s.strength, s.strength, s.intelligence, s.chance, s.agility]
  const one = (e: number, base: number, extra: number) => {
    const raw = Math.floor((base * (100 + Math.max(0, by[e] + s.power))) / 100) + s.damage + s.element[e] + extra
    const hit = raw * (1 + s.spell / 100) - (target?.flat[e] ?? 0)
    return Math.max(0, hit * (1 - (target?.percent[e] ?? 0) / 100))
  }
  // « Meilleur élément » : celui dont la caractéristique est la plus haute.
  const best = [1, 2, 3, 4].reduce((a, b) => (by[b] + s.element[b] > by[a] + s.element[a] ? b : a))
  const sum = (lines: Hit[], extra: number) => lines.reduce((t, [e, low, high]) => {
    const element = e === 5 ? best : e
    return t + (one(element, low, extra) + one(element, high, extra)) / 2
  }, 0)
  // Un sort à 0 % n'a pas de coup critique, quel que soit celui du personnage.
  const crit = spell.crit ? Math.min(1, Math.max(0, (spell.crit + s.crit) / 100)) : 0
  return spell.normal.length ? sum(spell.normal, 0) * (1 - crit) + sum(spell.critical, s.critDamage) * crit : 0
}

export interface Cast { spell: Spell; times: number; each: number }
export interface Turn { total: number; ap: number; casts: Cast[] }

function boosted(s: Stats, gains: [number, number][]): Stats {
  const next = { ...s }
  const keys = ['power', 'damage', 'crit', ...main] as const
  // Même ordre que dans le fichier : force, intelligence, chance, agilité.
  for (const [kind, value] of gains) next[keys[kind]] += value
  return next
}

/** Le tour qui frappe le plus une seule cible. Un sort et sa variante ne peuvent pas servir ensemble. */
export function bestTurn(list: Spell[], stats: Stats, ap: number, target?: Target, withBoosts = true): Turn {
  let best: Turn = { total: 0, ap: 0, casts: [] }
  // Les boosts purs d'abord, ceux qui frappent ensuite : ils profitent des premiers.
  const boosts = withBoosts ? list.filter((s) => s.gains.length && s.ap <= ap).sort((a, b) => a.normal.length - b.normal.length) : []
  const attempt = (from: number, now: Stats, left: number, casts: Cast[], total: number) => {
    const filled = fill(list, now, left, target, casts)
    if (total + filled.total > best.total + 1e-6) best = { total: total + filled.total, ap: ap - left + filled.ap, casts: [...casts, ...filled.casts] }
    for (let i = from; i < boosts.length; i++) {
      const b = boosts[i]
      if (b.ap > left || casts.some((c) => c.spell.pair === b.pair)) continue
      const each = damage(b, now, target)
      attempt(i + 1, boosted(now, b.gains), left - b.ap, [...casts, { spell: b, times: 1, each }], total + each)
    }
  }
  attempt(0, stats, ap, [], 0)
  return best
}

/** Répartit les PA restants entre les sorts, une variante par paire. */
function fill(list: Spell[], s: Stats, ap: number, target: Target | undefined, used: Cast[]): Turn {
  const pairs = new Map<number, { spell: Spell; each: number; most: number }[]>()
  for (const spell of list) {
    const already = used.find((c) => c.spell.pair === spell.pair)
    if (already && already.spell.id !== spell.id) continue
    const each = damage(spell, s, target)
    const most = Math.min(spell.casts - (already?.times ?? 0), Math.floor(ap / spell.ap))
    if (each > 0 && most > 0) pairs.set(spell.pair, [...(pairs.get(spell.pair) ?? []), { spell, each, most }])
  }
  let table: Turn[] = Array.from({ length: ap + 1 }, () => ({ total: 0, ap: 0, casts: [] }))
  for (const options of pairs.values()) {
    table = table.map((base, budget) => {
      let top = base
      for (const { spell, each, most } of options) {
        for (let times = 1; times <= most && times * spell.ap <= budget; times++) {
          const rest = table[budget - times * spell.ap]
          const total = rest.total + times * each
          if (total > top.total + 1e-6) top = { total, ap: rest.ap + times * spell.ap, casts: [...rest.casts, { spell, times, each }] }
        }
      }
      return top
    })
  }
  const top = table[ap]
  return { ...top, casts: [...top.casts].sort((a, b) => b.each - a.each) }
}
