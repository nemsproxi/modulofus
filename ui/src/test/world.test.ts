import { render, screen, within } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import almanax from '../data/almanax.json'
import { almanaxDay, needs } from '../lib/almanax'
import AlmanaxModule from '../lib/AlmanaxModule.svelte'
import TravelModule from '../lib/TravelModule.svelte'
import { key, nearestZaap, parsePosition, places, search, travel } from '../lib/world'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const writeText = vi.fn(async (_: string) => {})
let desk: Record<string, unknown>
beforeEach(() => {
  localStorage.clear()
  desk = { notes: '', tasks: [], timers: [], favorites: [] }
  invoke.mockReset()
  invoke.mockImplementation((async (c: string, a?: any) => {
    if (c === 'desk_get') return structuredClone(desk)
    if (c === 'craft_costs') return a.items.map(() => ({ total: 1200, craft: false, estimated: false, missing: 0, old: false, oldest: 1, lots: [], surplus: 0, suspicious: false, uncompared: false, blocked: false }))
  }) as never)
  writeText.mockClear()
  Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true })
})
const plain = (e: HTMLElement) => e.textContent!.replace(/\s+/g, ' ')

test('des positions connues sont justes', () => {
  // Recoupées avec d'autres sources lors de l'extraction.
  const at = (name: string) => places.filter((p) => p.name === name).map((p) => `${p.x},${p.y}`)
  expect(at('Casper Kolateur')).toEqual(['-76,-46'])
  expect(at('Mage Ax')).toContain('3,-21')
  expect(at('Kerubim Crépin')).toContain('3,-17')
  expect(places.filter((p) => p.kind === 'Zaap')).toHaveLength(48)
})
test('recherche sans accent, les zaaps et noms exacts d’abord', () => {
  expect(search('kerubim crepin')[0].name).toBe('Kerubim Crépin')
  expect(search('astrub')[0].kind).toBe('Zaap')
  expect(search('astrub', 'PNJ').every((p) => p.kind === 'PNJ')).toBe(true)
  expect(search('zzzz')).toEqual([])
})
test('une position en plein air passe avant l’intérieur du même endroit', () => {
  const ax = search('mage ax').filter((p) => p.name === 'Mage Ax')
  expect(ax).toHaveLength(1)
  expect(ax[0].world).toBe('')
})
test('aucun doublon : chaque ligne a sa propre clé', () => {
  for (const kind of ['PNJ', 'Divers', 'Transports']) {
    const keys = search('', kind, 5000).map(key)
    expect(new Set(keys).size, kind).toBe(keys.length)
  }
  expect(search('ninartu')).toHaveLength(1)
})
test('un lieu d’un autre monde prévient avant le clic et dans le message', async () => {
  render(TravelModule, { state: sample() })
  const place = places.find((p) => p.world === 'Srambad')!
  await user.type(await screen.findByRole('searchbox'), place.name)
  const row = screen.getAllByRole('listitem').find((r) => plain(r).includes('Srambad'))!
  expect(plain(row)).toContain('À utiliser dans Srambad')
  await user.click(within(row).getAllByRole('button')[0])
  expect(await screen.findByText(/^Copié : .*, à utiliser une fois dans Srambad$/)).toBeInTheDocument()
})
test('une liste coupée le dit', async () => {
  render(TravelModule, { state: sample() })
  await user.selectOptions(await screen.findByLabelText('Type de lieu'), 'PNJ')
  expect(screen.getAllByRole('listitem')).toHaveLength(8)
  await user.click(screen.getByRole('button', { name: 'Voir plus' }))
  expect(screen.getAllByRole('listitem')).toHaveLength(200)
  expect(plain(document.body)).toMatch(/200 sur 2 4\d\d/)
})
test('commande /travel et zaap le plus proche', () => {
  const ax = search('mage ax')[0]
  expect(travel(ax, false)).toBe('/travel 3,-21')
  expect(travel(ax, true)).toBe('/travel 3 -21')
  const near = nearestZaap(ax)!
  expect(near.zaap.kind).toBe('Zaap')
  expect(near.distance).toBeLessThan(15)
  // Un autre monde n'a pas les mêmes coordonnées : pas de zaap de la carte principale.
  expect(nearestZaap({ ...ax, world: 'Srambad' })?.zaap.world ?? 'Srambad').toBe('Srambad')
})
test('un clic copie la commande', async () => {
  render(TravelModule, { state: sample() })
  await user.type(await screen.findByRole('searchbox'), 'casper')
  await user.click(await screen.findByRole('button', { name: /^Casper Kolateur/ }))
  expect(writeText).toHaveBeenCalledWith('/travel -76,-46')
  expect(await screen.findByText('Copié : /travel -76,-46')).toBeInTheDocument()
})
test('Entrée copie le premier résultat', async () => {
  render(TravelModule, { state: sample() })
  await user.type(await screen.findByRole('searchbox'), 'casper{Enter}')
  expect(writeText).toHaveBeenCalledWith('/travel -76,-46')
})
test('filtre, favori et espace au lieu de la virgule', async () => {
  desk.favorites = [key(places.find((p) => p.name === 'Casper Kolateur')!)]
  render(TravelModule, { state: sample() })
  expect(await screen.findByRole('button', { name: /^Casper Kolateur/ })).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Retirer des favoris : Casper Kolateur' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { favorite: { place: (desk.favorites as string[])[0], on: false } } })
  await user.selectOptions(screen.getByLabelText('Type de lieu'), 'Zaap')
  await user.click(screen.getByRole('button', { name: 'Voir plus' }))
  expect(screen.getAllByRole('listitem')).toHaveLength(48)
  await user.click(screen.getByRole('checkbox', { name: 'Espace au lieu de la virgule' }))
  await user.click(screen.getAllByRole('button', { name: /^Château d'Amakna/ })[0])
  expect(writeText).toHaveBeenCalledWith('/travel 3 -5')
})
test('une position se tape ou se colle de plusieurs façons', () => {
  const cases: [string, [number, number] | null][] = [
    ['-12,5', [-12, 5]], ['/travel -12,5', [-12, 5]], ['/travel -12 5', [-12, 5]], ['[-12, 5]', [-12, 5]], [' 3 ; -5 ', [3, -5]], ['−12,5', [-12, 5]],
    ['12', null], ['', null], ['a,b', null], ['1,2,3', null], ['5000,1', null],
  ]
  for (const [text, at] of cases) expect(parsePosition(text), text).toEqual(at)
})
test('ajouter son propre lieu', async () => {
  render(TravelModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: 'Ajouter un lieu' }))
  await user.type(screen.getByLabelText('Nom du lieu'), 'Mon enclos')
  await user.type(screen.getByLabelText('Position'), '-12,5{Enter}')
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { addPlace: { name: 'Mon enclos', x: -12, y: 5 } } })
  expect(screen.queryByLabelText('Nom du lieu')).toBeNull()
})
test('une position illisible ou un refus gardent la saisie', async () => {
  render(TravelModule, { state: sample() })
  await user.click(await screen.findByRole('button', { name: 'Ajouter un lieu' }))
  await user.type(screen.getByLabelText('Nom du lieu'), 'Mon enclos')
  await user.type(screen.getByLabelText('Position'), 'là-bas{Enter}')
  expect(screen.getByText('Position illisible. Exemples : -12,5 ou /travel -12,5')).toBeInTheDocument()
  invoke.mockImplementation((async (c: string) => { if (c === 'desk_change') throw 'Ce lieu est déjà enregistré.'; return desk }) as never)
  await user.clear(screen.getByLabelText('Position'))
  await user.type(screen.getByLabelText('Position'), '-12,5{Enter}')
  expect(await screen.findByText('Ce lieu est déjà enregistré.')).toBeInTheDocument()
  expect(screen.getByLabelText('Nom du lieu')).toHaveValue('Mon enclos')
})
test('ses lieux : à l’accueil, dans la recherche, avec leur zaap, et supprimables', async () => {
  desk.places = [{ id: 4, name: 'Mon enclos', x: 3, y: -21 }]
  render(TravelModule, { state: sample() })
  const row = (await screen.findAllByRole('listitem'))[0]
  expect(plain(row)).toMatch(/Mon enclos.*zaap Cité d'Astrub à 5 cartes/)
  await user.click(within(row).getByRole('button', { name: /^Mon enclos/ }))
  expect(writeText).toHaveBeenCalledWith('/travel 3,-21')
  await user.type(screen.getByRole('searchbox'), 'enclos')
  expect(plain(screen.getAllByRole('listitem')[0])).toContain('Mon enclos')
  await user.clear(screen.getByRole('searchbox'))
  await user.selectOptions(screen.getByLabelText('Type de lieu'), 'Mes lieux')
  expect(screen.getAllByRole('listitem')).toHaveLength(1)
  await user.click(screen.getByRole('button', { name: 'Supprimer : Mon enclos' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { removePlace: 4 } })
})
test('PNJ introuvable : dire pourquoi', async () => {
  render(TravelModule, { state: sample() })
  await user.type(await screen.findByRole('searchbox'), 'zzzz')
  expect(screen.getByText('Rien trouvé')).toBeInTheDocument()
  await user.click(screen.getByRole('button', { name: 'Aide' }))
  expect(screen.getByRole('note')).toHaveTextContent("Tous les PNJ n'ont pas de position dans les fichiers du jeu")
})

const gift = 27734 // Joli cadeau de Nowel, 4 par personnage le 25 décembre 2026
/** `away` : retirés du compte. `stock` : ce que le jeu annonce, tous personnages réunis. */
function almanaxOn(at: Date, { accounts = ['Kiwi-Bleu'], almanax = {}, stock = {}, captures = {}, dressed = [] as string[] } = {}) {
  vi.useFakeTimers({ toFake: ['Date'], now: at })
  desk = { ...desk, captures, almanax: { day: '', done: [], away: [], ...almanax } }
  const base = invoke.getMockImplementation()!
  invoke.mockImplementation((async (c: string, a?: any) => {
    if (c === 'craft_prefs') return { stock }
    if (c === 'purse_get') return { hands: dressed.map((name) => ({ name, kamas: 1, today: 0 })) }
    if (c === 'craft_costs') return a.items.map(([, n]: number[]) => ({ total: n * 100, craft: false, estimated: false, missing: 0, old: false, oldest: 1, lots: [], surplus: 0, suspicious: false, uncompared: false, blocked: false }))
    return base(c as never, a)
  }) as never)
  const state = sample()
  state.accounts = accounts.map((name, id) => ({ ...state.accounts[0], id, name }))
  render(AlmanaxModule, { state })
}
const noon = new Date('2026-12-25T11:00:00Z')
const today = () => within(screen.getByRole('region', { name: "Aujourd'hui" }))
const following = () => screen.getAllByRole('listitem')
afterEach(() => vi.useRealTimers())

test('Almanax du jour, bonus, coût et jours suivants', async () => {
  almanaxOn(noon)
  const text = plain(document.body)
  expect(text).toContain('4 × Joli cadeau de Nowel')
  expect(text).toContain('Petits plaisirs de Nowel')
  expect(text, 'un seul personnage : rien de plus à lire').not.toContain('chacun')
  expect(await today().findByText('400')).toBeInTheDocument()
  expect(following()).toHaveLength(6)
  const tomorrow = following()[0].querySelector('details')!
  expect(tomorrow.open, 'les jours suivants tiennent sur une ligne').toBe(false)
  expect(plain(tomorrow.querySelector('summary')!)).toBe('DemainPoil de barbe du Shamansot400')
  expect(plain(tomorrow)).toMatch(/4 × Poil de barbe du Shamansot.*chances d'obtenir du butin/)
  expect(invoke).toHaveBeenCalledWith('craft_costs', { items: expect.arrayContaining([[gift, 4]]) })
})
test('Almanax de l’équipe : personnages connus, moins le stock et ceux qui l’ont faite', async () => {
  almanaxOn(noon, { accounts: ['Kiwi-Bleu', 'Prune'], captures: { Mangue: [2354] }, dressed: ['Prune', 'Mirabelle'], stock: { [gift]: 5 }, almanax: { day: '2026-12-25', done: ['Prune'], away: ['Mirabelle'] } })
  expect(await today().findByText('300')).toBeInTheDocument()
  const text = () => today().getByRole('group').parentElement!.textContent!.replace(/\s+/g, ' ')
  expect(text()).toContain('8 × Joli cadeau de Nowel')
  expect(text()).toContain('4 chacun, 5 en stock, manque 3')
  expect(text()).toContain('5 981 kamas chacun')
  expect(text()).toContain('Offrande 1/3')
  expect(today().getAllByRole('checkbox').map((c) => c.getAttribute('aria-label'))).toEqual(['Kiwi-Bleu', 'Prune', 'Mangue'].map((n) => `Offrande faite : ${n}`))
  expect(plain(following()[0]), 'demain, toute l’équipe').toContain('12 × Poil de barbe du Shamansot')
  await user.click(today().getByRole('checkbox', { name: 'Offrande faite : Mangue' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { offered: { character: 'Mangue', day: '2026-12-25', on: true } } })
  await user.click(screen.getByRole('button', { name: 'Équipe' }))
  await user.click(screen.getByRole('checkbox', { name: 'Compter Mirabelle' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { almanaxFor: { character: 'Mirabelle', on: true } } })
})
test('Almanax : faite par tous, d’un clic', async () => {
  almanaxOn(noon, { accounts: ['Kiwi-Bleu', 'Prune', 'Mangue'], almanax: { day: '2026-12-25', done: ['Prune'], away: ['Mangue'] } })
  await user.click(await screen.findByRole('button', { name: 'Tout cocher' }))
  const said = invoke.mock.calls.filter(([c]) => c === 'desk_change').map(([, a]) => (a as { change: { offered: { character: string } } }).change.offered.character)
  expect(said, 'ni celui qui l’a faite, ni celui qui ne la fait pas').toEqual(['Kiwi-Bleu'])
})
test('Almanax : tout le monde l’a faite, ou tout est en stock', async () => {
  almanaxOn(noon, { stock: { 11229: 4 }, almanax: { day: '2026-12-25', done: ['Kiwi-Bleu'] } })
  expect(await today().findByText('fait')).toBeInTheDocument()
  expect(await within(following()[0]).findByText('en stock')).toBeInTheDocument()
  expect(invoke).not.toHaveBeenCalledWith('craft_costs', { items: expect.arrayContaining([[11229, expect.anything()]]) })
})
test('Almanax : à minuit à Paris, tout se décoche', async () => {
  almanaxOn(new Date('2026-12-25T23:30:00Z'), { almanax: { day: '2026-12-25', done: ['Kiwi-Bleu'] } })
  expect(plain(document.body)).toContain('4 × Poil de barbe du Shamansot')
  await screen.findAllByText('400')
  expect(today().getByRole('checkbox')).not.toBeChecked()
  expect([almanaxDay(new Date('2026-07-14T21:59:00Z')), almanaxDay(new Date('2026-07-14T22:00:00Z'))]).toEqual(['2026-07-14', '2026-07-15'])
})
test('un même stock ne sert pas à deux jours', () => {
  const day = { item: 1, quantity: 4, heads: 2 }
  expect(needs([day, { ...day, item: 2 }, day], { 1: 10 })).toEqual([
    { need: 8, stock: 8, missing: 0 }, { need: 8, stock: 0, missing: 8 }, { need: 8, stock: 2, missing: 6 },
  ])
})
test('Almanax terminé : prévenir au lieu de se taire', () => {
  vi.useFakeTimers({ toFake: ['Date'], now: new Date(2029, 0, 1) })
  try {
    render(AlmanaxModule, { state: sample() })
    expect(screen.getByText(/s'arrête au 15 décembre 2027/)).toBeInTheDocument()
  } finally { vi.useRealTimers() }
})
test('chaque jour de l’Almanax est présent une fois', () => {
  const days = almanax.days.map((d) => d[0] as string)
  expect(new Set(days).size).toBe(366)
  for (let i = 1; i < days.length; i++) expect((Date.parse(days[i]) - Date.parse(days[i - 1])) / 86_400_000, days[i]).toBe(1)
})

