import { render, screen, within } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { beforeEach, expect, test, vi } from 'vitest'
import { backend, sample } from '../api'
import almanax from '../data/almanax.json'
import archis from '../data/archimonstres.json'
import AlmanaxModule from '../lib/AlmanaxModule.svelte'
import ArchiModule from '../lib/ArchiModule.svelte'
import TravelModule from '../lib/TravelModule.svelte'
import { key, nearestZaap, parsePosition, places, search, travel } from '../lib/world'

const user = userEvent.setup()
const invoke = vi.spyOn(backend, 'invoke')
const writeText = vi.fn(async (_: string) => {})
let desk: Record<string, unknown>
beforeEach(() => {
  localStorage.clear()
  desk = { notes: '', tasks: [], timers: [], favorites: [], captures: { 'Kiwi-Bleu': [2354] } }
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
  expect(plain(row)).toContain('Commande à utiliser une fois dans Srambad')
  await user.click(within(row).getAllByRole('button')[0])
  expect(await screen.findByText(/^Copié : .*, à utiliser une fois dans Srambad$/)).toBeInTheDocument()
})
test('une liste coupée le dit', async () => {
  render(TravelModule, { state: sample() })
  await user.selectOptions(await screen.findByLabelText('Type de lieu'), 'PNJ')
  expect(screen.getAllByRole('listitem')).toHaveLength(200)
  expect(plain(document.body)).toMatch(/200 premiers sur 2 4\d\d, précise ta recherche/)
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
  expect(plain(row)).toMatch(/Mon enclos.*Mes lieux.*Zaap/)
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
  expect(screen.getByText(/Tous les PNJ n'ont pas de position dans les fichiers du jeu/)).toBeInTheDocument()
})

test('Almanax du jour, bonus, coût et jours suivants', async () => {
  vi.useFakeTimers({ toFake: ['Date'], now: new Date(2026, 11, 25, 10) })
  try {
    render(AlmanaxModule, { state: sample() })
    const text = plain(document.body)
    expect(text).toContain('4 × Joli cadeau de Nowel')
    expect(text).toContain('Petits plaisirs de Nowel')
    expect(await screen.findAllByText(/1 200/)).not.toHaveLength(0)
    expect(screen.getAllByRole('listitem')).toHaveLength(7)
    expect(invoke).toHaveBeenCalledWith('craft_costs', { items: expect.arrayContaining([[27734, 4]]) })
  } finally { vi.useRealTimers() }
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

test('archimonstres : cocher par personnage, chercher par zone', async () => {
  render(ArchiModule, { state: sample() })
  expect(await screen.findByText('1 / 286')).toBeInTheDocument()
  await user.type(screen.getByRole('searchbox'), 'cimetiere')
  const row = screen.getAllByRole('listitem').find((r) => plain(r).includes('Sousourizoto'))!
  expect(within(row).getByRole('checkbox')).toBeChecked()
  await user.click(within(row).getByRole('checkbox'))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { capture: { character: 'Kiwi-Bleu', monster: 2354, on: false } } })
  await user.selectOptions(screen.getByLabelText('Personnage'), 'Prune')
  expect(await screen.findByText('0 / 286')).toBeInTheDocument()
})
test('archimonstres : le personnage choisi ne change pas tout seul', async () => {
  const { rerender } = render(ArchiModule, { state: sample() })
  await screen.findByText('1 / 286')
  await rerender({ state: { ...sample(), accounts: sample().accounts.filter((a) => a.name !== 'Kiwi-Bleu').reverse() } })
  expect(screen.getByLabelText('Personnage')).toHaveValue('Kiwi-Bleu')
})
test('archimonstres : effacer un ancien personnage', async () => {
  desk.captures = { Ancien: [2354] }
  render(ArchiModule, { state: sample() })
  await user.selectOptions(await screen.findByLabelText('Personnage'), 'Ancien')
  await user.click(screen.getByRole('button', { name: 'Effacer les captures de Ancien' }))
  await user.click(screen.getByRole('button', { name: 'Oui, effacer' }))
  expect(invoke).toHaveBeenCalledWith('desk_change', { change: { forgetCaptures: 'Ancien' } })
})
test('archimonstres : cacher ceux qu’on a', async () => {
  render(ArchiModule, { state: sample() })
  await screen.findByText('1 / 286')
  await user.click(screen.getByRole('checkbox', { name: 'Seulement ceux qui manquent' }))
  expect(plain(document.body)).not.toContain('Sousourizoto')
  expect(archis.monsters).toHaveLength(286)
})
test('archimonstres sans compte ouvert ni capture', async () => {
  desk.captures = {}
  render(ArchiModule, { state: { ...sample(), accounts: [] } })
  expect(await screen.findByText(/Connecte un personnage/)).toBeInTheDocument()
})
test('chasse au trésor : la fenêtre s’ouvre, et un échec est dit', async () => {
  render(TravelModule, { state: sample() })
  await user.click(screen.getByRole('button', { name: 'Chasse au trésor' }))
  expect(invoke).toHaveBeenCalledWith('hunt_open')
  invoke.mockImplementation((async (c: string) => { if (c === 'hunt_open') throw 'pas ouverte' }) as never)
  await user.click(screen.getByRole('button', { name: 'Chasse au trésor' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('pas ouverte')
})
