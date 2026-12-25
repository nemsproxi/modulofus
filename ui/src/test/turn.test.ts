import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import { bestTurn, classes, damage, fromOutfit, invested, type Spell, spells, type Stats } from '../lib/turn'
import TurnModule from '../lib/TurnModule.svelte'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const none: Stats = { strength: 0, intelligence: 0, chance: 0, agility: 0, power: 0, damage: 0, element: [0, 0, 0, 0, 0], crit: 0, critDamage: 0, spell: 0 }
const spell = (id: number, more: Partial<Spell>): Spell => ({ id, name: `s${id}`, pair: id, ap: 3, minRange: 1, range: 5, casts: 9, crit: 0, normal: [[1, 10, 10]], critical: [[1, 10, 10]], gains: [], depends: false, ...more })
const iop = classes.find((c) => c.name === 'Iop')!.id
beforeEach(() => {
  localStorage.clear()
  invoke.mockReset()
  invoke.mockImplementation((async (c: string) => (c === 'outfits' ? [{ account: 'Kiwi-Bleu', level: 200, items: [], effects: { 118: 700, 111: 5, 112: 40, 115: 30 } }] : undefined)) as never)
})

test('dégâts : caractéristique, puissance, fixes, critiques et résistances', () => {
  const s = { ...none, strength: 300, power: 100, damage: 7, element: [0, 3, 0, 0, 0] }
  expect(damage(spell(1, {}), s)).toBe(60)
  expect(damage(spell(1, {}), s, { percent: [0, 50, 0, 0, 0], flat: [0, 10, 0, 0, 0] })).toBe(25)
  expect(damage(spell(1, { crit: 50, critical: [[1, 20, 20]] }), { ...s, critDamage: 10 })).toBe((60 + 120) / 2)
  // Un sort sans critique n'en fait jamais.
  expect(damage(spell(1, {}), { ...s, crit: 80, critDamage: 100 })).toBe(60)
  // Meilleur élément : ici la terre.
  expect(damage(spell(1, { normal: [[5, 10, 10]], critical: [[5, 10, 10]] }), s)).toBe(60)
})
test('points de caractéristique d’un niveau 200', () => {
  expect([invested(200), invested(1), invested(21)]).toEqual([498, 100, 200])
})
test('le booster ne sert que s’il rapporte', () => {
  const [hit, boost] = [spell(1, { casts: 4 }), spell(2, { normal: [], critical: [], gains: [[0, 300]] })]
  expect(bestTurn([hit, boost], none, 12).casts.map((c) => [c.spell.id, c.times])).toEqual([[2, 1], [1, 3]])
  expect(bestTurn([hit, boost], none, 5).casts.map((c) => [c.spell.id, c.times])).toEqual([[1, 1]])
  // Sa variante devient impossible.
  expect(bestTurn([hit, { ...boost, pair: 1 }], none, 12).casts.map((c) => c.spell.id)).toEqual([1])
})
test('le tour trouvé vaut toujours celui d’une recherche complète', () => {
  const s = { ...none, strength: 400, intelligence: 250, chance: 300, agility: 350, damage: 30, crit: 20, critDamage: 15 }
  // Sans boost, toutes les répartitions possibles sont essayées.
  const all = (list: Spell[], ap: number, used: Map<number, number> = new Map()): number => {
    if (!list.length) return 0
    const [first, ...rest] = list
    let best = all(rest, ap, used)
    if (used.has(first.pair)) return best
    for (let n = 1; n <= first.casts && n * first.ap <= ap; n++) best = Math.max(best, n * damage(first, s) + all(rest, ap - n * first.ap, new Map(used).set(first.pair, n)))
    return best
  }
  for (const c of classes.slice(0, 6)) {
    const list = spells(c.id, 200).filter((x) => x.normal.length).slice(0, 12).map((x) => ({ ...x, gains: [] }))
    for (const ap of [6, 9, 12]) expect(bestTurn(list, s, ap).total, `${c.name} ${ap}`).toBeCloseTo(all(list, ap), 4)
  }
})
test('données : sorts connus et rangs selon le niveau', () => {
  expect(classes).toHaveLength(20)
  const wrath = spells(iop, 200).find((x) => x.name === 'Colère de Iop')!
  expect(wrath).toMatchObject({ ap: 7, casts: 1, normal: [[1, 81, 100]] })
  expect(spells(iop, 1).length).toBeLessThan(spells(iop, 200).length)
  for (const c of classes) expect(bestTurn(spells(c.id, 200), { ...none, strength: 500, intelligence: 500, chance: 500, agility: 500 }, 12).total, c.name).toBeGreaterThan(200)
})
test('tenue : bonus de panoplie et points dans le meilleur élément', () => {
  const { stats, ap } = fromOutfit({ account: 'a', level: 200, items: [], effects: { 118: 700, 157: 50, 111: 5 } })
  expect([stats.strength, stats.chance, ap]).toEqual([650 + 498, 0, 12])
})
test('module : tenue reçue, classe choisie une fois, valeur corrigée puis rendue', async () => {
  const { unmount } = render(TurnModule, { state: sample() })
  await user.selectOptions(await screen.findByRole('combobox', { name: 'Personnage' }), 'Kiwi-Bleu')
  await user.selectOptions(screen.getByRole('combobox', { name: 'Classe' }), 'Iop')
  expect(screen.getByText(/^Meilleur tour, 1[012] PA$/)).toBeInTheDocument()
  const force = screen.getByRole('textbox', { name: 'Force' })
  expect(force).toHaveValue('1198')
  await user.clear(force)
  await user.type(force, '10{Enter}')
  expect(screen.getByText('corrigé')).toBeInTheDocument()
  await user.clear(force)
  await user.tab()
  expect(force).toHaveValue('1198')
  unmount()
  render(TurnModule, { state: sample() })
  expect(await screen.findByRole('combobox', { name: 'Classe' })).toHaveDisplayValue('Iop')
})
