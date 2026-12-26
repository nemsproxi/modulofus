import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import { circuit, departure, fields, length, resources, type Stop } from '../lib/harvest'
import HarvestModule from '../lib/HarvestModule.svelte'
import ModuleView from '../lib/ModuleView.svelte'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const writeText = vi.fn(async () => {})
beforeEach(() => {
  localStorage.clear()
  writeText.mockClear()
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
  invoke.mockReset()
  invoke.mockImplementation((async (c: string, a?: { items: number[] }) => (c === 'craft_worth' ? a!.items.map((i) => [i, 12, null]) : undefined)) as never)
})
const at = (x: number, y: number, count = 1): Stop => ({ x, y, count, world: '' })
const id = (name: string) => resources.find((r) => r.name === name)!.id

test('données : chaque ressource a des cartes, et les cinq métiers sont là', () => {
  expect(new Set(resources.map((r) => r.job))).toEqual(new Set(['Alchimiste', 'Bûcheron', 'Mineur', 'Paysan', 'Pêcheur']))
  const zones = new Set(fields(resources.map((r) => r.id)).map((z) => z.name))
  for (const closed of ['Test conventionné', 'Cartes de combat', 'Tutoriel guidé']) expect(zones).not.toContain(closed)
  for (const r of resources) expect(fields([r.id]).length, r.name).toBeGreaterThan(0)
})
test('zones : la plus fournie d’abord, et deux ressources s’additionnent', () => {
  const [wheat, both] = [fields([id('Blé')]), fields([id('Blé'), id('Orge')])]
  expect(wheat.map((z) => z.count)).toEqual(wheat.map((z) => z.count).sort((a, b) => b - a))
  expect(both.reduce((s, z) => s + z.count, 0)).toBeGreaterThan(wheat.reduce((s, z) => s + z.count, 0))
})
test('poissons : un banc qui en donne deux n’est compté qu’une fois', () => {
  const by = (...names: string[]) => new Map(fields(names.map(id)).map((z) => [z.key, z.count]))
  const [one, two, both] = [by('Goujon'), by('Truite'), by('Goujon', 'Truite')]
  for (const [key, count] of both) expect(count, key).toBe(Math.max(one.get(key) ?? 0, two.get(key) ?? 0))
  // Deux tailles de bancs s'additionnent.
  expect([...by('Goujon', 'Brochet').values()].reduce((s, n) => s + n, 0)).toBeGreaterThan([...one.values()].reduce((s, n) => s + n, 0))
})
test('circuit : boucle sans détour, cartes les plus fournies gardées', () => {
  const ring = [at(0, 0), at(3, 3), at(3, 0), at(0, 3), at(1, 0), at(2, 3), at(2, 0), at(1, 3)]
  expect(length(circuit(ring, 30))).toBe(12)
  expect(circuit([at(0, 0, 1), at(5, 5, 9), at(6, 5, 8)], 2).map((p) => p.count).sort()).toEqual([8, 9])
  expect([circuit([], 5), length([at(1, 1)])]).toEqual([[], 0])
})
test('circuit : une carte isolée et pauvre est laissée de côté, une riche est gardée', () => {
  const patch = [at(0, 0, 20), at(1, 0, 20), at(1, 1, 20), at(0, 1, 20)]
  expect(circuit([...patch, at(9, 9, 5)], 30)).toHaveLength(4)
  expect(circuit([...patch, at(3, 1, 30)], 30)).toHaveLength(5)
})
test('circuit : aucune carte doublée sur une vraie zone, et peu de cartes écartées', () => {
  for (const z of fields([id('Bois de Frêne'), id('Ortie')])) {
    const loop = circuit(z.stops, 80)
    expect(new Set(loop.map((p) => `${p.x},${p.y}`)).size).toBe(loop.length)
    expect(loop.length, z.name).toBeGreaterThanOrEqual(Math.min(80, z.stops.length) * 0.6)
  }
})
test('choisir une ressource, une zone, puis suivre le circuit', async () => {
  render(HarvestModule, { state: sample() })
  await user.click(screen.getByRole('tab', { name: 'Paysan' }))
  await user.click(await screen.findByRole('button', { name: /^Blé/ }))
  await user.click(screen.getByRole('button', { name: /^Voir les zones/ }))
  const best = fields([id('Blé')])[0]
  await user.click(screen.getAllByRole('button', { name: new RegExp(`^${best.name}`) })[0])
  const loop = circuit(best.stops, 30)
  await user.click(screen.getByRole('button', { name: 'Copier le départ' }))
  expect(writeText).toHaveBeenLastCalledWith(`/travel ${loop[0].x},${loop[0].y}`)
  await user.click(screen.getByRole('button', { name: /^Copier la suite \(2\// }))
  expect(writeText).toHaveBeenLastCalledWith(`/travel ${loop[1].x},${loop[1].y}`)
  // Seules les prochaines cartes sont listées, les autres sur demande.
  expect(screen.getByRole('button', { name: new RegExp(`^Carte 2 : ${loop[1].x},${loop[1].y}`) })).toHaveAttribute('aria-current', 'step')
  expect(screen.queryByRole('button', { name: new RegExp(`^Carte ${loop.length} :`) })).toBeNull()
  await user.click(screen.getByRole('button', { name: `Voir les ${loop.length} cartes` }))
  await user.click(screen.getByRole('button', { name: new RegExp(`^Carte ${loop.length} :`) }))
  expect(writeText).toHaveBeenLastCalledWith(`/travel ${loop.at(-1)!.x},${loop.at(-1)!.y}`)
})
test('demandée par la recherche : la zone la plus fournie, au départ déjà copié', async () => {
  localStorage.setItem('harvest', JSON.stringify({ picked: [id('Ortie')], most: 12 }))
  let target: string | null = 'Blé>'
  invoke.mockImplementation((async (c: string) => (c === 'take_target' ? target : undefined)) as never)
  const best = fields([id('Blé')])[0]
  const { unmount } = render(ModuleView, { id: 'harvest', state: sample() })
  expect(await screen.findByRole('heading', { name: best.name })).toBeInTheDocument()
  const start = departure(id('Blé'))!
  expect(screen.getByRole('button', { name: new RegExp(`^Carte 1 : ${start.x},${start.y}`) }), 'le même départ').toHaveAttribute('aria-current', 'step')
  expect(screen.getByRole('button', { name: /^Copier la suite \(2\// })).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Zones' }))
  expect(screen.getByRole('button', { name: 'Retirer : Blé' })).toBeInTheDocument()
  unmount()
  target = 'Blé'
  render(ModuleView, { id: 'harvest', state: sample() })
  expect(await screen.findByRole('button', { name: /^Copier le départ/ }), 'rien de copié : à copier').toBeInTheDocument()
})
test('un choix déjà fait ouvre directement les zones, et se retire', async () => {
  localStorage.setItem('harvest', JSON.stringify({ picked: [id('Blé')] }))
  render(HarvestModule, { state: sample() })
  expect(screen.getAllByRole('button', { name: new RegExp(`^${fields([id('Blé')])[0].name}`) }).length).toBeGreaterThan(0)
  await user.click(screen.getByRole('button', { name: 'Retirer : Blé' }))
  expect(screen.getByText(/Aucune ressource choisie/)).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Choisir des ressources' }))
  expect(screen.getAllByRole('tab')).toHaveLength(5)
})
