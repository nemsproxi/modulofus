import data from '../data/donjons.json'

export interface Monster {
  id: number; name: string; level: number; life: number; ap: number; mp: number
  /** Neutre, terre, feu, eau, air. */
  percent: number[]; flat: number[]
  dodgeAp: number; dodgeMp: number
  /** Objet, puis taux à 100 de prospection. */
  loot: [number, number][]
}
export interface Dungeon {
  name: string; level: number; at: [number, number, string] | null; rooms: number
  keys: [number, number][]; bosses: Monster[]; others: Monster[]; wins: [string, string][]
  /** Mécaniques du boss, d'après les textes du jeu. */
  notes: [string, string][]
  /** Quêtes liées : numéro et nom. */
  quests: [number, string][]
}
type RawMonster = [string, number, number, number, number, number[], number[], number[], number[]]
type RawDungeon = [string, number, [number, number, string] | null, number, [number, number][], number[], number[], [string, string][], [string, string][], [number, string][]]

export const elements = ['Neutre', 'Terre', 'Feu', 'Eau', 'Air']
export const items = data.items as Record<string, string>
/** Objets d'entrée dont ModuloFus ne suit pas le prix. */
export const others = data.others as Record<string, string>
const raw = data.monsters as unknown as Record<string, RawMonster>
const monster = (id: number): Monster => {
  const [name, level, life, ap, mp, percent, flat, dodge, list] = raw[id]
  const loot: [number, number][] = []
  for (let i = 0; i < list.length; i += 2) loot.push([list[i], list[i + 1]])
  return { id, name, level, life, ap, mp, percent, flat, dodgeAp: dodge[0], dodgeMp: dodge[1], loot }
}
export const dungeons: Dungeon[] = (data.dungeons as unknown as RawDungeon[]).map(([name, level, at, rooms, keys, bosses, others, wins, notes, quests]) => ({
  name, level, at, rooms, keys, bosses: bosses.map(monster), others: others.map(monster), wins, notes, quests,
}))

export type Worth = Map<number, { sale: number | null; cost: number | null }>
/** Taux réel avec cette prospection. */
export const rate = (base: number, prospecting: number) => Math.min(100, (base * prospecting) / 100)

/** Butin moyen des boss pour un personnage, et objets sans prix. */
export function bossLoot(d: Dungeon, worth: Worth, prospecting: number): { value: number; unknown: number } {
  let [value, unknown] = [0, 0]
  for (const [item, base] of d.bosses.flatMap((b) => b.loot)) {
    const sale = worth.get(item)?.sale ?? null
    if (sale === null) unknown += 1
    else value += (sale * rate(base, prospecting)) / 100
  }
  return { value: Math.round(value), unknown }
}
/** Clé et objets d'entrée d'un personnage. `null` : un prix manque. Ceux dont le prix n'est pas suivi ne comptent pas. */
export function entry(d: Dungeon, worth: Worth): number | null {
  let total = 0
  for (const [item, n] of d.keys) {
    if (others[item]) continue
    const cost = worth.get(item)?.cost ?? null
    if (cost === null) return null
    total += cost * n
  }
  return total
}
