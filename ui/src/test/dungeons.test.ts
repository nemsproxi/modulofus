import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import { chance, removed } from '../lib/combat'
import { bossLoot, dungeons, entry, items, others, type Worth } from '../lib/dungeons'
import { guide } from '../lib/links'
import quests from '../data/quetes.json'
import DungeonsModule from '../lib/DungeonsModule.svelte'
import QuestsModule from '../lib/QuestsModule.svelte'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const writeText = vi.fn(async () => {})
beforeEach(() => {
  localStorage.clear()
  writeText.mockClear()
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
  invoke.mockReset()
  invoke.mockImplementation((async (c: string, a?: { items: number[] }) => (c === 'craft_worth' ? a!.items.map((i) => [i, 1000, 500]) : undefined)) as never)
})
const plain = () => document.body.textContent!.replace(/\s+/g, ' ')
const royal = dungeons.find((d) => d.name === 'Cour du Bouftou Royal')!

test('données : boss, clé, résistances et noms', () => {
  expect(dungeons.length).toBeGreaterThan(130)
  expect(royal.bosses[0]).toMatchObject({ name: 'Bouftou Royal', life: 610, percent: [35, 20, 20, 25, 5] })
  for (const d of dungeons) {
    for (const [id] of d.keys) expect(items[id] ?? others[id], `${d.name} ${id}`).toBeTruthy()
    expect(d.bosses.length, d.name).toBeGreaterThan(0)
    for (const [, goal] of d.wins) expect(goal).not.toContain('[challenge')
    for (const [id] of d.bosses.flatMap((b) => b.loot)) expect(items[id], `${d.name} ${id}`).toBeTruthy()
  }
})
test('retrait : bornes, et chaque point retiré rend le suivant plus dur', () => {
  expect(chance(100, 100, 6, 6)).toBe(0.5)
  expect([chance(1000, 1, 6, 6), chance(1, 1000, 6, 6), chance(100, 0, 0, 6)]).toEqual([0.9, 0.1, 0])
  const two = removed(100, 100, 6, 2)
  expect(two.any).toBeCloseTo(0.75)
  expect(two.mean).toBeCloseTo(0.5 + 0.5 * 0.5 + 0.5 * chance(100, 100, 5, 6))
  expect(removed(1000, 1, 1, 5).mean).toBeLessThanOrEqual(1)
})
test('butin et clé', () => {
  const worth: Worth = new Map([[886, { sale: 1000, cost: null }], [1568, { sale: null, cost: 700 }]])
  expect(bossLoot(royal, worth, 100)).toEqual({ value: 530, unknown: 2 })
  expect(bossLoot(royal, worth, 400).value).toBe(1000)
  expect([entry(royal, worth), entry(royal, new Map())]).toEqual([700, null])
  // Le prix de cette clé n'est pas suivi : le donjon reste chiffrable.
  expect(entry(dungeons.find((d) => d.name === 'Donjon des Larves')!, new Map())).toBe(0)
})
test('fiche : trajet, clé, faiblesse et guide', async () => {
  render(DungeonsModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'bouftou royal{Enter}')
  expect(screen.getByText('Air 5 %')).toHaveClass('weak')
  await user.click(screen.getByRole('button', { name: 'Copier le trajet' }))
  expect(writeText).toHaveBeenCalledWith('/travel 2,-34')
  await user.click(screen.getByRole('button', { name: 'Ouvrir le guide' }))
  expect(invoke).toHaveBeenCalledWith('open_site', { url: 'https://www.dofuspourlesnoobs.com/cour-du-bouftou-royal.html' })
  await user.click(screen.getByRole('button', { name: 'Chercher' }))
  expect(invoke).toHaveBeenCalledWith('open_site', { url: 'https://www.google.com/search?q=site%3Adofuspourlesnoobs.com%20Cour%20du%20Bouftou%20Royal' })
  await user.click(screen.getByRole('tab', { name: 'Retrait PA/PM' }))
  expect(plain()).toMatch(/Bouftou RoyalEsquive 19 PA, 27 PM ?−\d,\d PA/)
})
test('fiche : mécanique du boss et quêtes liées, qui existent toutes', async () => {
  const known = new Set((quests.quests as unknown as [number][]).map((q) => q[0]))
  for (const d of dungeons) for (const [id, name] of d.quests) expect(known.has(id), `${d.name} ${name}`).toBe(true)
  for (const d of dungeons) for (const [, text] of d.notes) expect(text).not.toMatch(/[{}<>]|#\d/)
  render(DungeonsModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'comte harebourg{Enter}')
  expect(screen.getByText(/Alternance : lorsqu'il est attaqué/)).toBeInTheDocument()
  const [id, name] = dungeons.find((d) => d.name === 'Donjon du Comte Harebourg')!.quests[0]
  await user.click(screen.getByRole('button', { name }))
  expect(invoke).toHaveBeenCalledWith('open_on', { id: 'quests', target: String(id) })
})
test('guide : adresse directe seulement quand elle est sûre', () => {
  expect([guide('Clairière du Chêne Mou'), guide("Antre d'El Piko"), guide('Quoi ?')]).toEqual([null, null, null])
  expect(guide('Offrande à Kuri')).toMatch(/calendrier-de-lalmanax\.html$/)
})
test('rentabilité pour toute l’équipe', async () => {
  render(DungeonsModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Rentabilité' }))
  expect(await screen.findByText(/pour 3 personnages/)).toBeInTheDocument()
})
test('quête : départ, étape et guide', async () => {
  render(QuestsModule, { state: sample() })
  await user.type(screen.getByRole('searchbox'), 'wogew')
  await user.click(await screen.findByRole('button', { name: /^Wogew l'hewmite/ }))
  await user.click(screen.getByRole('button', { name: /Vaincre 1 × Wabbit Gm/ }))
  expect(writeText).toHaveBeenCalledWith('/travel 25,-8')
  await user.click(screen.getByRole('button', { name: 'Fiche DofusDB' }))
  expect(invoke).toHaveBeenCalledWith('open_site', { url: 'https://dofusdb.fr/fr/database/quest/18' })
})
